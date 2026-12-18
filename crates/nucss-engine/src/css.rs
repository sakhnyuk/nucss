//! The cascade: which rules of the app's stylesheet apply to a node, their declarations in
//! cascade order, custom properties, and the node's computed layout style.
//!
//! Matching is `css-match`, custom properties `css-vars`, declarations onto Taffy styles
//! `css-values`. This module ties them to the layout nodes: the
//! engine's state (stylesheet, environment, `calc()` table), the tree as matching sees it, and
//! a restyle pass that runs before every layout and computes only the nodes marked for it.
//!
//! A node's style, lowest to highest: its defaults (NitroUI's `layout` prop semantics for a node
//! without a `className`, CSS initial values for a node with one), the declarations of the
//! rules that match it (layers, specificity, source order), the `!important` ones (layers in
//! reverse), and its `layout` prop, which is its inline style ([`crate::style::merge_props`]).
//! A node that no rule matches and that has no `className` keeps its `layout` prop style as it
//! is: the engine changes nothing CSS doesn't declare.

use std::cell::RefCell;
use std::cmp::Reverse;
use std::collections::HashMap;
use std::rc::Rc;

use css_match::{FxBuild, FxHasher, MatchCache, MatchTree, Position, Sheet, Siblings};
use css_values::{Calcs, Lens};
use css_vars::Vars;
use css_schema::{ComponentId, CustomDecl, State, Style as Decl};
use taffy::CoreStyle as _;
use taffy::CalcHandle;

use crate::intern::{ClassInterner, ClassListId, ClassListSlot};
use crate::node::{self, Node};
use crate::style::{merge_props, nitro_default};

pub(crate) type PaintList = Vec<(css_schema::StyleProp, css_paint::StyleValue)>;

/// A component id no type selector names: the element of NitroUI's own components.
pub(crate) const NO_ELEMENT: ComponentId = ComponentId {
    catalog: u16::MAX,
    index: u16::MAX,
};

/// The engine's state: one per UI thread, like the tree.
pub(crate) struct Engine {
    sheet: Option<Sheet>,
    cache: MatchCache,
    /// Where each node is among its siblings, per list, for structural selectors: built once per
    /// list, extended when a child is appended, and dropped on other changes (`children_changed`),
    /// so `:nth-child` on a long list costs O(siblings), not O(siblings²).
    siblings: Siblings<*mut Node>,
    /// Styles shared in this restyle pass, by what they come from (`ShareKey`).
    share: HashMap<ShareKey, (u64, Rc<Cascaded>), FxBuild>,
    /// Interned ancestor bloom filters for this restyle pass (`0` is `[0; 4]`).
    bloom_intern: HashMap<[u64; 4], u32, FxBuild>,
    bloom_next_id: u32,
    /// Cached `(parent_bloom_id, kind_id) -> bool`: true when every complex rule candidate of
    /// `kind_id` is rejected by `parent_bloom`. Cleared at the start of every `restyle()`.
    complex_excluded: HashMap<(u32, u32), bool, FxBuild>,
    /// Pre-match style sharing cache for this restyle pass (`(style_id, rules_len, cascaded)`).
    pre_share: HashMap<PreShareKey, (u64, u32, Rc<Cascaded>), FxBuild>,
    /// The last comparison of two custom property maps that aren't shared, in this restyle pass:
    /// the nodes under a node whose variables changed share its maps, old and new, and compare the
    /// same pair.
    vars_compared: Option<(Vars, Vars, bool)>,
    /// The next `Inherited::id`.
    next_style_id: u64,
    /// Interned, reference-counted class lists (`CssNode::class_list`).
    classes: ClassInterner,
    /// The kinds of node (element and sorted classes) by their number (`CssNode::kind_id`); 0 is
    /// a node of NitroUI's own with no class.
    kinds: HashMap<u64, Vec<Kind>, FxBuild>,
    /// How many kinds have a number.
    kind_count: u32,
    /// Base bloom bits (component + classes) for each `kind_id`.
    kind_blooms: Vec<[u64; 4]>,
    /// The states rules can read on each kind of node (`css_match::Sheet::states_of`), by its
    /// number; for this stylesheet.
    kind_states: Vec<Option<u16>>,
    /// The reader bits of the node being styled (`readers_changed`), kept to allocate once.
    reader_scratch: Vec<u64>,
    /// Reusable buffers for one node's cascade (`style_one`), kept to allocate once.
    cascade_scratch: CascadeScratch,
    /// A style read the surface (viewport or container units, `env()`) since the stylesheet was
    /// loaded: a new window size or safe area restyles every node only then.
    reads_env: bool,
    /// Which `@container` conditions of the stylesheet have a `style()` query, by index.
    style_conditions: Vec<bool>,
    /// What the root inherits: the registered custom properties at their initial values, for
    /// a color scheme (`dark`); kept, so every pass hands the same shared map down.
    top_vars: Option<(bool, Vars)>,
    media: css_match::Env,
    units: css_values::Env,
    /// The `@media` conditions that hold, by index into the stylesheet's `media`.
    bits: Vec<bool>,
    /// The environment was set by the native module; until then the viewport of the main root
    /// (the first root solved with a finite size) stands in for it.
    env_set: bool,
    main_root: Option<usize>,
    /// The roots solved so far and the viewport each was solved in: a change of the stylesheet or
    /// the environment lays them out again ([`relayout`]), as NitroUI's renderer would after a
    /// commit. A portal root's viewport is NaN × NaN.
    roots: Vec<(usize, f32, f32)>,
    /// What the stylesheet's selectors read of the tree's structure, for marking.
    reads: Reads,
    /// The native painter (`nuc_set_painter`).
    pub(crate) painter: Option<Painter>,
    /// The host's state-tracker hook (`nuc_set_state_tracker` / `nuc_set_node_state_tracker`).
    state_tracker: Option<StateTracker>,
    /// Nodes waiting for native `:active` / `:hover` observers to be attached.
    track_queue: Vec<*mut Node>,
    /// Nodes with paint changes queued by the restyle pass.
    paint_queue: Vec<*mut Node>,
    /// Pending paint changes per node, keyed by node address; present iff `CssNode::PAINT_PENDING`
    /// is set (exact invariant: no empty entry is stored).
    paint_pending: HashMap<usize, PendingPaint, FxBuild>,
    /// Reusable wire encoding buffer for unshared paint diffs (taken before calling the host).
    encode_scratch: Vec<u8>,
    /// Reusable zero-copy batch paint buffer for `nuc_set_paint_batch` / `nuc_set_node_paint_batch`.
    paint_batch: PaintBatch,
    /// Depth of active `flush_paint_batch` host callbacks (non-zero while batch entries are live
    /// on the Rust stack outside `Engine`).
    flushing_batch: u32,
    /// Nodes destroyed while `flushing_batch > 0` so post-callback bookkeeping skips them.
    flush_forgotten: Vec<*mut Node>,
    /// Parents whose views' order (`crate::stacking`) is computed again after the restyle pass.
    pub(crate) stack_dirty: Vec<*mut Node>,
    /// Nodes whose `-nuc-hit` bits are computed again after the restyle pass.
    pub(crate) hit_dirty: Vec<*mut Node>,
    /// The stacking state of the nodes that have some (`crate::stacking::Stack`), by address.
    pub(crate) stacks: HashMap<usize, crate::stacking::Stack, FxBuild>,
    /// Painted texts whose view marked them dirty (`text_dirtied`).
    text_queue: Vec<*mut Node>,
    /// Every `calc()` of every node's computed style.
    pub(crate) calcs: Calcs,
    /// Bumped when the stylesheet or the environment changes: every node is styled again.
    generation: u64,
    /// Transitions and animations: the host's animator (`crate::motion`).
    pub(crate) motion: crate::motion::Motion,
    /// Nodes whose `container-type` was set to other than `normal` (some may be `normal` again):
    /// what a layout checks for a new container box ([`containers_moved`]).
    containers: Vec<*mut Node>,
    /// The document root, the web's `document.documentElement`: a node of the engine's own, in no
    /// tree, never laid out or painted. It takes classes and attributes (`nuc_document_root`), is
    /// the only node `:root` matches, and is the parent of every tree's root for selectors and
    /// inheritance: what it computes (custom properties, `color`, fonts) every tree inherits, and
    /// the values JS reads are its (`crate::values`). Made with the first stylesheet.
    pub(crate) doc_root: Option<usize>,
    /// What `rem` is outside the document root: its computed `font-size` (CSS Values 4 §6.1.1),
    /// which starts as the root font size (16 pt times the user's text scale). `@media` keeps the
    /// initial one.
    rem: f32,
    /// The texts with styled runs (`crate::runs`).
    pub(crate) runs: crate::runs::Texts,
    /// Inline CSS custom properties set from JS (`nuc_node_set_var`), keyed by node address;
    /// only looked up when `CssNode::INLINE_VARS` is set.
    inline_vars: HashMap<usize, Vec<CustomDecl>, FxBuild>,
    /// Per-node custom property watchers (`nuc_node_watch_value`).
    pub(crate) watchers: crate::values::NodeWatchers,
    /// Number of live nodes with a `dir` attribute; 0 skips tree walks for `:dir()`.
    dir_nodes: usize,
    /// Shared empty paint list so layout-only nodes allocate no `Rc<PaintList>`.
    empty_paint: Rc<PaintList>,
    /// Cached `css_paint::Inherited::root(rf)` keyed by `rf` bits.
    root_paint: Option<(f32, Rc<css_paint::Inherited>)>,
}

impl Engine {
    fn new() -> Engine {
        Engine {
            sheet: None,
            cache: MatchCache::new(),
            siblings: Siblings::new(),
            share: HashMap::default(),
            bloom_intern: HashMap::default(),
            bloom_next_id: 1,
            complex_excluded: HashMap::default(),
            pre_share: HashMap::default(),
            vars_compared: None,
            kind_states: Vec::new(),
            reader_scratch: Vec::new(),
            cascade_scratch: CascadeScratch::default(),
            next_style_id: 1,
            classes: ClassInterner::new(),
            kinds: HashMap::from_iter([(
                kind_hash(NO_ELEMENT, &[]),
                vec![(NO_ELEMENT, Vec::new(), 0)],
            )]),
            kind_count: 1,
            kind_blooms: vec![css_match::own_bloom(NO_ELEMENT, &[])],
            reads_env: false,
            style_conditions: Vec::new(),
            top_vars: None,
            // css-match's environment starts as an iOS phone's; the platform
            // is the one this engine is built for.
            media: css_match::Env {
                platform: target_platform(),
                ..css_match::Env::new(0.0, 0.0)
            },
            units: css_values::Env::default(),
            bits: Vec::new(),
            env_set: false,
            main_root: None,
            roots: Vec::new(),
            reads: Reads::default(),
            painter: None,
            state_tracker: None,
            track_queue: Vec::new(),
            paint_queue: Vec::new(),
            paint_pending: HashMap::default(),
            encode_scratch: Vec::new(),
            paint_batch: PaintBatch::default(),
            flushing_batch: 0,
            flush_forgotten: Vec::new(),
            stack_dirty: Vec::new(),
            hit_dirty: Vec::new(),
            stacks: HashMap::default(),
            text_queue: Vec::new(),
            calcs: Calcs::default(),
            generation: 0,
            motion: crate::motion::Motion::default(),
            containers: Vec::new(),
            doc_root: None,
            rem: 0.0,
            runs: crate::runs::Texts::default(),
            inline_vars: HashMap::default(),
            watchers: crate::values::NodeWatchers::default(),
            dir_nodes: 0,
            empty_paint: Rc::new(Vec::new()),
            root_paint: None,
        }
    }

    fn root_paint(&mut self) -> Rc<css_paint::Inherited> {
        let rf = self.rf();
        if let Some((cached_rf, paint)) = &self.root_paint
            && cached_rf.to_bits() == rf.to_bits()
        {
            return Rc::clone(paint);
        }
        let paint = Rc::new(css_paint::Inherited::root(rf));
        self.root_paint = Some((rf, Rc::clone(&paint)));
        paint
    }

    #[inline]
    fn intern_bloom(&mut self, bloom: [u64; 4]) -> u32 {
        if bloom == [0; 4] {
            return 0;
        }
        *self.bloom_intern.entry(bloom).or_insert_with(|| {
            let id = self.bloom_next_id;
            self.bloom_next_id = self
                .bloom_next_id
                .checked_add(1)
                .expect("bloom id overflow");
            id
        })
    }

    /// The root font size: 16 pt times the user's text scale.
    fn rf(&self) -> f32 {
        self.media.root_font_size
    }

    /// `rem` below the document root: its font size once styled, the root font size before.
    fn rem(&self) -> f32 {
        if self.rem > 0.0 { self.rem } else { self.rf() }
    }

    fn refresh_bits(&mut self) {
        let bits = self
            .sheet
            .as_ref()
            .map(|s| s.condition_bits(&self.media))
            .unwrap_or_default();
        if bits != self.bits {
            self.bits = bits;
            self.generation += 1;
        }
    }
}

/// One paint or resize item handed to a batch painter (`nuc_set_paint_batch` /
/// `nuc_set_node_paint_batch`). When `records` is null and `length == 0`, the item is a `resized`
/// notification for `target`; otherwise `records[..length]` are `css-paint` wire records valid only
/// for the callback's duration.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct NUCPaintItem {
    pub target: *mut std::ffi::c_void,
    pub records: *const u8,
    pub length: usize,
}

const _: () = assert!(std::mem::size_of::<NUCPaintItem>() == 3 * std::mem::size_of::<usize>());

pub(crate) type OwnerPaintBatchFn = unsafe extern "C" fn(*const NUCPaintItem, usize);
pub(crate) type NodePaintBatchFn =
    unsafe extern "C" fn(*const NUCPaintItem, usize, *mut u32, usize) -> usize;

/// The native painter's hooks: `paint(owner, records, length)` applies a node's changed visual
/// properties, `resized(owner)` says a painted view got a new size.
#[derive(Clone, Copy)]
pub(crate) struct Painter {
    pub(crate) paint: unsafe extern "C" fn(*mut std::ffi::c_void, *const u8, usize),
    pub(crate) paint_batch: Option<OwnerPaintBatchFn>,
    pub(crate) resized: unsafe extern "C" fn(*mut std::ffi::c_void),
    /// A painted text's view set its text again (NitroUI builds it from its props): the CSS text
    /// styles go back over it, before it is measured.
    pub(crate) text_changed: unsafe extern "C" fn(*mut std::ffi::c_void),
    /// The hooks above take the node instead of its owner (`nuc_set_node_painter`, Android, where
    /// NitroUI's frame owner is not its view), and `paint` says whether the view was found.
    pub(crate) by_node: Option<NodePainter>,
}

/// The painter's hooks addressed by node (`nuc_set_node_painter`): `paint` returns `false` when it
/// found no view for the node, and the engine keeps the changes for the next solve.
#[derive(Clone, Copy)]
pub(crate) struct NodePainter {
    pub(crate) paint: unsafe extern "C" fn(*mut Node, *const u8, usize) -> bool,
    pub(crate) paint_batch: Option<NodePaintBatchFn>,
    pub(crate) resized: unsafe extern "C" fn(*mut Node),
    pub(crate) text_changed: unsafe extern "C" fn(*mut Node),
}

impl Painter {
    #[inline]
    fn has_batch(&self) -> bool {
        match self.by_node {
            Some(p) => p.paint_batch.is_some(),
            None => self.paint_batch.is_some(),
        }
    }

    #[inline]
    fn target(&self, n: *mut Node, owner: *mut std::ffi::c_void) -> *mut std::ffi::c_void {
        if self.by_node.is_some() {
            n.cast()
        } else {
            owner
        }
    }

    /// Hands a node's records to the painter; `false` if it found no view for the node.
    ///
    /// # Safety
    ///
    /// `n` is live, on this thread; `owner` is its frame owner.
    unsafe fn paint(&self, n: *mut Node, owner: *mut std::ffi::c_void, bytes: &[u8]) -> bool {
        crate::trace::count!(crate::trace::Counter::PaintBuffers);
        crate::trace::count!(crate::trace::Counter::PaintBytes, bytes.len());
        // SAFETY: the painter registered these functions for exactly these calls.
        unsafe {
            match self.by_node {
                Some(p) => (p.paint)(n, bytes.as_ptr(), bytes.len()),
                None => {
                    (self.paint)(owner, bytes.as_ptr(), bytes.len());
                    true
                }
            }
        }
    }

    /// # Safety
    ///
    /// As [`Painter::paint`].
    unsafe fn resized(&self, n: *mut Node, owner: *mut std::ffi::c_void) {
        // SAFETY: as above.
        unsafe {
            match self.by_node {
                Some(p) => (p.resized)(n),
                None => (self.resized)(owner),
            }
        }
    }

    /// # Safety
    ///
    /// As [`Painter::paint`].
    unsafe fn text_changed(&self, n: *mut Node, owner: *mut std::ffi::c_void) {
        // SAFETY: as above.
        unsafe {
            match self.by_node {
                Some(p) => (p.text_changed)(n),
                None => (self.text_changed)(owner),
            }
        }
    }
}

pub(crate) fn set_painter(painter: Option<Painter>) {
    let stranded = ENGINE.with(|e| {
        let mut e = e.borrow_mut();
        e.painter = painter;
        if e.paint_batch.entries.is_empty() {
            Vec::new()
        } else {
            e.paint_batch.owned_buf.clear();
            e.paint_batch.items_scratch.clear();
            std::mem::take(&mut e.paint_batch.entries)
        }
    });
    for entry in stranded {
        match entry.payload {
            PaintBatchPayload::Resized => {}
            PaintBatchPayload::Shared(list, bytes) => {
                // SAFETY: `entry.node` is live (destroyed nodes are removed in `forget`).
                unsafe { requeue_failed_paint(entry.node, PendingPaint::Shared(list, bytes)) };
            }
            PaintBatchPayload::Owned { records, .. } => {
                // SAFETY: as above.
                unsafe { requeue_failed_paint(entry.node, PendingPaint::Owned(records)) };
            }
        }
    }
}

pub(crate) fn set_paint_batch(paint_batch: Option<OwnerPaintBatchFn>) {
    ENGINE.with(|e| {
        if let Some(p) = e.borrow_mut().painter.as_mut()
            && p.by_node.is_none()
        {
            p.paint_batch = paint_batch;
        }
    });
}

pub(crate) fn set_node_paint_batch(paint_batch: Option<NodePaintBatchFn>) {
    ENGINE.with(|e| {
        if let Some(p) = e.borrow_mut().painter.as_mut()
            && let Some(np) = p.by_node.as_mut()
        {
            np.paint_batch = paint_batch;
        }
    });
}

pub(crate) fn painter() -> Option<Painter> {
    ENGINE.with(|e| e.borrow().painter)
}

/// The host's state-tracker hook: attaches native `:active` / `:hover` observers to a view whose
/// node matches state rules (including after a hot stylesheet update).
#[derive(Clone, Copy)]
pub(crate) enum StateTracker {
    /// Addressed by the node's frame owner (iOS); returns `false` when the host view is not
    /// available yet, keeping the node queued until `nuc_deliver_held` or the next solve.
    Owner(unsafe extern "C" fn(*mut std::ffi::c_void, *mut Node, u8) -> bool),
    /// Addressed by the node (Android); returns `false` when the view is not registered yet,
    /// keeping the node queued until `nuc_deliver_held` or the next solve.
    Node(unsafe extern "C" fn(*mut Node, u8) -> bool),
}

pub(crate) fn set_state_tracker(tracker: Option<StateTracker>) {
    crate::ffi::drain_destroys();
    let cleared = ENGINE.with(|e| {
        let mut e = e.borrow_mut();
        e.state_tracker = tracker;
        if tracker.is_none() {
            std::mem::take(&mut e.track_queue)
        } else {
            Vec::new()
        }
    });
    for n in cleared {
        // SAFETY: every node in `track_queue` is live after `drain_destroys()`.
        unsafe { node::at(n) }.css.set(node::CssNode::TRACK_QUEUED, false);
    }
}

fn state_tracker() -> Option<StateTracker> {
    ENGINE.with(|e| e.borrow().state_tracker)
}

thread_local! {
    pub(crate) static ENGINE: RefCell<Engine> = RefCell::new(Engine::new());
    /// The document root (`Engine::doc_root`), for matching without a borrow of the engine: the
    /// parent of every tree's root as selectors see it (`Tree::parent`). Null until made.
    static DOC: std::cell::Cell<*mut Node> = const { std::cell::Cell::new(std::ptr::null_mut()) };
}

/// A `calc()` of a computed style, for Taffy.
pub(crate) fn resolve_calc(handle: CalcHandle, basis: f32) -> f32 {
    ENGINE.with(|e| e.borrow().calcs.resolve(handle, basis))
}

pub(crate) fn resolve_calc_with_size(handle: CalcHandle, basis: f32, size: f32) -> f32 {
    ENGINE.with(|e| e.borrow().calcs.resolve_with_size(handle, basis, size))
}

/// The keys of the stylesheet's image table, in table order (`StyleSheet::images`): what a host
/// matches the images it ships against (the bundler plugin registers each under its key).
pub(crate) fn image_keys() -> Vec<String> {
    ENGINE.with(|e| {
        e.borrow()
            .sheet
            .as_ref()
            .map_or_else(Vec::new, |s| s.stylesheet().images.iter().map(|i| i.path.clone()).collect())
    })
}

/// The `calc-size()` expressions of the tree under `root`: their calc indices and the nodes
/// they lay out.
///
/// # Safety
///
/// `root` and the owners of the table's sized expressions are live nodes on this thread.
pub(crate) unsafe fn sized_in(root: *mut Node) -> Vec<(u32, *mut Node)> {
    ENGINE.with(|e| {
        let e = e.borrow();
        e.calcs
            .sized()
            .iter()
            .filter(|s| s.owner != 0)
            .filter_map(|s| {
                let owner = s.owner as *mut Node;
                let mut top = owner;
                // SAFETY: the caller's contract.
                while !unsafe { node::at(top) }.parent.is_null() {
                    top = unsafe { node::at(top) }.parent;
                }
                (top == root).then_some((s.index, owner))
            })
            .collect()
    })
}

/// The size keyword a `calc()` handle reads.
pub(crate) fn size_basis(handle: CalcHandle) -> Option<css_schema::SizeBasis> {
    ENGINE.with(|e| e.borrow().calcs.expr(handle).and_then(|x| x.size_basis()))
}

/// Stores the size measured for a `calc-size()`; whether it changed.
pub(crate) fn set_size(index: u32, size: f32) -> bool {
    ENGINE.with(|e| e.borrow_mut().calcs.set_size(index, size))
}

/// Loads the app's stylesheet (`nuc-css`'s output). Every node is styled again.
pub(crate) fn set_stylesheet(bytes: &[u8]) -> Result<(), String> {
    crate::trace::span!(crate::trace::Phase::SheetLoad);
    let (sheet, _diagnostics) = Sheet::from_bytes(bytes).map_err(|d| d.message)?;
    install(sheet);
    Ok(())
}

/// An empty stylesheet until the app loads one, once one of nucss's components exists:
/// those are CSS boxes whether or not the app has CSS (a tree of NitroUI's own components alone
/// is never styled).
pub(crate) fn ensure_sheet() {
    // The document root is made with the first stylesheet: once it exists there is one (a cell's
    // read, not a borrow of the engine, at every element set).
    if !DOC.with(std::cell::Cell::get).is_null() {
        return;
    }
    if ENGINE.with(|e| e.borrow().sheet.is_none()) {
        install(Sheet::new(&css_schema::StyleSheet::default()).0);
    }
}

/// The document root (`Engine::doc_root`), made the first time.
pub(crate) fn document_root() -> *mut Node {
    if let Some(n) = ENGINE.with(|e| e.borrow().doc_root) {
        return n as *mut Node;
    }
    let n = crate::ffi::NLCreate(1.0);
    // SAFETY: just made; the engine's own, in no tree.
    unsafe { node::at(n) }.css.set(node::CssNode::VALUES_ONLY, true);
    ENGINE.with(|e| e.borrow_mut().doc_root = Some(n as usize));
    DOC.with(|d| d.set(n));
    n
}

/// Whether `n` is the document root.
pub(crate) fn is_document_root(n: *mut Node) -> bool {
    DOC.with(std::cell::Cell::get) == n
}

/// Sets or removes an inline CSS custom property (`--*`, case-sensitive) on node `n` (including
/// the document root). `None` or `Some("")` removes it; whitespace-only `" "` is a valid empty
/// token list. Returns `false` if `name` does not start with `--` or `value` fails CSS syntax
/// parsing (leaving any previous value unchanged).
///
/// # Safety
///
/// `n` is a live node on this thread, outside a layout.
pub(crate) unsafe fn set_inline_var(n: *mut Node, name: &str, value: Option<&str>) -> bool {
    if !name.starts_with("--") {
        return false;
    }
    if crate::ffi::drain_destroys().contains(&(n as usize)) {
        return false;
    }
    ensure_sheet();
    let changed = match value {
        None | Some("") => {
            // SAFETY: the caller's contract.
            let node = unsafe { node::at(n) };
            if !node.css.has_inline_vars() {
                return true;
            }
            ENGINE.with(|e| {
                let mut e = e.borrow_mut();
                let key = n as usize;
                let Some(list) = e.inline_vars.get_mut(&key) else {
                    return false;
                };
                let before = list.len();
                list.retain(|d| d.name != name);
                if list.len() == before {
                    return false;
                }
                if list.is_empty() {
                    e.inline_vars.remove(&key);
                    node.css.set(node::CssNode::INLINE_VARS, false);
                }
                true
            })
        }
        Some(text) => {
            let Ok(components) = css_vars::parse_components(text) else {
                return false;
            };
            // SAFETY: the caller's contract.
            let node = unsafe { node::at(n) };
            ENGINE.with(|e| {
                let mut e = e.borrow_mut();
                let list = e.inline_vars.entry(n as usize).or_default();
                if let Some(existing) = list.iter_mut().find(|d| d.name == name) {
                    if existing.value == components {
                        return false;
                    }
                    existing.value = components;
                } else {
                    list.push(CustomDecl {
                        name: name.to_owned(),
                        value: components,
                    });
                }
                node.css.set(node::CssNode::INLINE_VARS, true);
                true
            })
        }
    };
    if changed {
        // SAFETY: the caller's contract.
        unsafe {
            if is_document_root(n) {
                document_vars_changed(n);
            } else {
                mark(n, false);
            }
        }
    }
    true
}

/// An inline custom property on the document root changed: no selector matches differently, so
/// `MatchCache` and `generation` stay intact. Marking the document root (and solved roots for
/// multi-root apps) lets `doc_root`'s new `style_id` cascade with cached selector matches.
///
/// # Safety
///
/// `doc` is the live document root on the UI thread, outside a layout.
unsafe fn document_vars_changed(doc: *mut Node) {
    // SAFETY: `doc` is the engine's live document root.
    unsafe { node::at(doc) }.css.set_restyle(true);
    // Mark every solved root so multi-root apps restyle every tree after `doc` settles on the
    // first root's pass, without clearing `MatchCache` or bumping `generation`.
    let roots = ENGINE.with(|e| e.borrow().roots.clone());
    for (r, _, _) in roots {
        // SAFETY: `set_inline_var` drained destroys, so every entry in `e.roots` is live.
        let node = unsafe { node::at(r as *mut Node) };
        node.css.set_restyle(true);
        node.css.set_subtree(true);
    }
    // SAFETY: the caller's contract.
    unsafe { relayout() };
    crate::values::changed();
}

/// The document root's classes or attributes changed: every tree is styled and laid out again
/// (as for a new stylesheet: a theme class on the root reaches anything), and JS's values may
/// have changed.
///
/// # Safety
///
/// On the UI thread, outside a layout.
pub(crate) unsafe fn document_changed() {
    ENGINE.with(|e| {
        let mut e = e.borrow_mut();
        e.cache = MatchCache::new();
        e.generation += 1;
    });
    // SAFETY: the caller's contract.
    unsafe { relayout() };
    crate::values::changed();
}

fn install(sheet: Sheet) {
    document_root();
    ENGINE.with(|e| {
        let mut e = e.borrow_mut();
        let style_conds = style_conditions(sheet.stylesheet());
        e.reads = Reads::of(sheet.stylesheet(), &style_conds);
        e.style_conditions = style_conds;
        e.top_vars = None;
        e.motion.sheet = crate::motion::sheet_declares(sheet.stylesheet());
        e.sheet = Some(sheet);
        e.cache = MatchCache::new();
        e.kind_states.clear();
        e.reads_env = false;
        e.bits.clear();
        e.refresh_bits();
        e.runs.sheet_changed();
        e.generation += 1;
    });
}

/// What `@media`, viewport units and `env()` read.
pub(crate) struct Environment {
    pub(crate) width: f32,
    pub(crate) height: f32,
    pub(crate) dark: bool,
    /// The user's text scale: `rem` is 16 pt times it.
    pub(crate) text_scale: f32,
    /// Safe area: top, right, bottom, left.
    pub(crate) safe_area: [f32; 4],
}

/// The color scheme alone (`prefers-color-scheme`, `light-dark()`); whether it changed.
pub(crate) fn set_dark(dark: bool) -> bool {
    ENGINE.with(|e| {
        let mut e = e.borrow_mut();
        if e.media.dark == dark {
            return false;
        }
        e.media.dark = dark;
        e.generation += 1;
        e.refresh_bits();
        true
    })
}

/// The platform this engine is built for: what `@media (platform: …)` answers to. A host has
/// nothing to say about it: an engine built for Android runs on Android.
pub const fn target_platform() -> css_schema::Platform {
    use css_schema::Platform;
    if cfg!(target_os = "android") {
        Platform::Android
    } else if cfg!(any(target_os = "ios", target_os = "tvos", target_os = "visionos")) {
        Platform::Ios
    } else if cfg!(target_os = "macos") {
        Platform::Macos
    } else if cfg!(target_os = "windows") {
        Platform::Windows
    } else if cfg!(target_os = "linux") {
        Platform::Linux
    } else {
        Platform::Web
    }
}

/// The platform `@media (platform: …)` reads, for a test of another platform's stylesheet on
/// this machine.
pub(crate) fn set_platform(platform: css_schema::Platform) {
    ENGINE.with(|e| {
        let mut e = e.borrow_mut();
        e.media.platform = platform;
        e.refresh_bits();
    });
}

/// `prefers-reduced-motion`; whether a media condition changed with it (only rules under such a
/// condition read it).
pub(crate) fn set_reduced_motion(reduce: bool) -> bool {
    ENGINE.with(|e| {
        let mut e = e.borrow_mut();
        if e.media.reduced_motion == reduce {
            return false;
        }
        e.media.reduced_motion = reduce;
        let before = e.generation;
        e.refresh_bits();
        e.generation != before
    })
}

/// `prefers-contrast`; whether a media condition changed with it.
pub(crate) fn set_contrast(contrast: css_schema::Contrast) -> bool {
    ENGINE.with(|e| {
        let mut e = e.borrow_mut();
        if e.media.contrast == contrast {
            return false;
        }
        e.media.contrast = contrast;
        let before = e.generation;
        e.refresh_bits();
        e.generation != before
    })
}

/// The window alone: size, text scale and safe area; the color scheme stays as it is. Whether
/// anything changed.
pub(crate) fn set_window(width: f32, height: f32, text_scale: f32, safe_area: [f32; 4]) -> bool {
    ENGINE.with(|e| {
        let mut e = e.borrow_mut();
        let before = e.generation;
        e.env_set = true;
        let env = Environment {
            width,
            height,
            dark: e.media.dark,
            text_scale,
            safe_area,
        };
        apply_environment(&mut e, &env);
        e.generation != before
    })
}

pub(crate) fn set_environment(env: &Environment) {
    crate::trace::span!(crate::trace::Phase::Environment);
    ENGINE.with(|e| {
        let mut e = e.borrow_mut();
        e.env_set = true;
        apply_environment(&mut e, env);
    });
}

fn apply_environment(e: &mut Engine, env: &Environment) {
    let [top, right, bottom, left] = env.safe_area;
    let before = (
        e.media.width,
        e.media.height,
        e.media.dark,
        e.media.root_font_size,
        e.units,
    );
    e.media.width = env.width;
    e.media.height = env.height;
    e.media.dark = env.dark;
    e.media.root_font_size = 16.0 * env.text_scale;
    e.media.safe_area = css_match::Insets {
        top,
        right,
        bottom,
        left,
    };
    e.units = css_values::Env {
        width: env.width,
        height: env.height,
        safe_area: css_values::Insets {
            top,
            right,
            bottom,
            left,
        },
        keyboard_bottom: 0.0,
    };
    let after = (
        e.media.width,
        e.media.height,
        e.media.dark,
        e.media.root_font_size,
        e.units,
    );
    // Viewport units, `env()`, `rem` and `light-dark()` read the environment beside `@media`
    // (whose conditions `refresh_bits` follows): the size and the safe area restyle only when a
    // style read them.
    let (size_before, size_after) = ((before.0, before.1, before.4), (after.0, after.1, after.4));
    let rest_changed = (before.2, before.3) != (after.2, after.3);
    if rest_changed
        || (size_before != size_after && (e.reads_env || e.reads.viewport_in_containers))
    {
        e.generation += 1;
    }
    e.refresh_bits();
}

/// Remembers a root and the viewport it is solved in.
pub(crate) fn solved(root: *mut Node, width: f32, height: f32) {
    ENGINE.with(|e| {
        let mut e = e.borrow_mut();
        let key = root as usize;
        match e.roots.iter_mut().find(|(r, _, _)| *r == key) {
            Some(entry) => *entry = (key, width, height),
            None => e.roots.push((key, width, height)),
        }
    });
}

/// Whether `n` is a solved tree root currently known to the engine.
pub(crate) fn is_root(n: *mut Node) -> bool {
    let key = n as usize;
    ENGINE.with(|e| e.borrow().roots.iter().any(|(r, _, _)| *r == key))
}

/// Lays out again every root solved so far that is still a root, in the viewport it was last
/// solved in, and delivers the frames: what changes of the stylesheet or the environment need,
/// which NitroUI's renderer does not know of (its `requestLayout` is internal to it).
///
/// # Safety
///
/// Every root remembered is live (a destroyed node is forgotten, see [`forget`]) and the call is
/// on the UI thread, outside a layout.
pub(crate) unsafe fn relayout() {
    crate::ffi::drain_destroys();
    let roots = ENGINE.with(|e| e.borrow().roots.clone());
    for (root, width, height) in roots {
        // A root destroyed (elsewhere) while the others were laid out is forgotten by now.
        let live = ENGINE.with(|e| e.borrow().roots.iter().any(|(r, _, _)| *r == root));
        if !live {
            continue;
        }
        let root = root as *mut Node;
        // SAFETY: the caller's contract.
        unsafe {
            if !node::at(root).parent.is_null() {
                continue;
            }
            crate::layout::solve(root, width, height);
            crate::apply::apply(root);
        }
    }
}

/// Lays out again the tree `n` is in, in the viewport its root was last solved in, and delivers
/// its frames: what a change NitroUI's renderer doesn't know of needs (a state from a native
/// observer). Styles never reach across trees, so the other roots wait for their own solves; a
/// tree whose root was never solved waits for its first.
///
/// # Safety
///
/// `n` and its ancestors are live, on the UI thread, outside a layout.
pub(crate) unsafe fn relayout_root_of(n: *mut Node, only_if_dirty: bool) {
    if crate::ffi::drain_destroys().contains(&(n as usize)) {
        return;
    }
    let mut root = n;
    // SAFETY: the caller's contract.
    unsafe {
        while !node::at(root).parent.is_null() {
            root = node::at(root).parent;
        }
    }
    // Native size changes require a dirty layout. CSS state changes can need a
    // restyle before the layout cache is invalidated.
    if only_if_dirty && !unsafe { node::at(root) }.dirty() {
        return;
    }
    let key = root as usize;
    let solved = ENGINE.with(|e| {
        e.borrow()
            .roots
            .iter()
            .find(|(r, _, _)| *r == key)
            .map(|(_, w, h)| (*w, *h))
    });
    if let Some((width, height)) = solved {
        // SAFETY: the caller's contract.
        unsafe {
            crate::layout::solve(root, width, height);
            crate::apply::apply(root);
        }
    }
}

/// The main root's viewport stands in for the environment's size until the native module sets
/// it. Only the first root solved with a finite size counts: a modal sheet or another root
/// laid out at another size must not flip the media conditions back and forth.
pub(crate) fn viewport_hint(root: *mut Node, width: f32, height: f32) {
    if !(width.is_finite() && height.is_finite()) {
        return;
    }
    ENGINE.with(|e| {
        let mut e = e.borrow_mut();
        let main = *e.main_root.get_or_insert(root as usize);
        if main != root as usize {
            return;
        }
        if e.env_set || (e.media.width == width && e.media.height == height) {
            return;
        }
        let env = Environment {
            width,
            height,
            dark: e.media.dark,
            text_scale: e.media.root_font_size / 16.0,
            safe_area: [0.0; 4],
        };
        apply_environment(&mut e, &env);
    });
}

/// Before a node is destroyed: its `calc()`s leave the table.
///
/// # Safety
///
/// `n` is a live node on this thread.
/// The sizes of the engine's registries of nodes on this thread — roots, size-query containers,
/// paint and text queues, sibling indexes, motion's holding and animating lists — for tests that
/// check none keeps a node that is gone.
pub(crate) fn registry_sizes() -> [usize; 11] {
    ENGINE.with(|e| {
        let e = e.borrow();
        [
            e.roots.len(),
            e.containers.len(),
            e.paint_queue.len(),
            e.text_queue.len(),
            e.siblings.len(),
            e.motion.holding_len(),
            e.motion.animating.len(),
            e.track_queue.len(),
            e.inline_vars.len(),
            e.watchers.watched_nodes(),
            e.watchers.dirty_len(),
        ]
    })
}

pub(crate) unsafe fn forget(n: *mut Node) {
    // What the engine keeps for a text with runs or for a run: only such a node has any (read before its flags go).
    // SAFETY: the caller's contract.
    let bits = unsafe { node::at(n) }.css.bits;
    let runs = bits & (node::CssNode::RUN | node::CssNode::RUNS) != 0;
    let has_inline_vars = bits & node::CssNode::INLINE_VARS != 0;
    let watched = bits & node::CssNode::WATCHED_VARS != 0;
    let track_queued = bits & node::CssNode::TRACK_QUEUED != 0;
    let paint_pending = bits & node::CssNode::PAINT_PENDING != 0;
    // SAFETY: the caller's contract.
    let had_dir = unsafe { node::at(n) }.css.has_dir_attr();
    // SAFETY: the caller's contract.
    unsafe { node::at(n) }.css.forget_flags();
    // SAFETY: the caller's contract.
    let calcs = unsafe { node::at(n) }.css.take_calcs();
    // SAFETY: the caller's contract.
    let class_list = std::mem::take(&mut unsafe { node::at(n) }.css.class_list);
    ENGINE.with(|e| {
        let mut e = e.borrow_mut();
        e.classes.release(class_list);
        if !calcs.is_empty() {
            e.calcs.release(calcs);
        }
        if e.main_root == Some(n as usize) {
            e.main_root = None;
        }
        if !e.roots.is_empty() {
            e.roots.retain(|(r, _, _)| *r != n as usize);
        }
        if !e.containers.is_empty() {
            e.containers.retain(|c| *c != n);
        }
        if !e.paint_queue.is_empty() {
            e.paint_queue.retain(|q| *q != n);
        }
        if !e.paint_batch.entries.is_empty() {
            e.paint_batch.entries.retain(|entry| entry.node != n);
        }
        if e.flushing_batch > 0 {
            e.flush_forgotten.push(n);
        }
        if paint_pending {
            e.paint_pending.remove(&(n as usize));
        }
        if !e.text_queue.is_empty() {
            e.text_queue.retain(|q| *q != n);
        }
        if track_queued {
            e.track_queue.retain(|q| *q != n);
        }
        if has_inline_vars {
            e.inline_vars.remove(&(n as usize));
        }
        if watched {
            e.watchers.forget(n);
        }
        if had_dir {
            e.dir_nodes = e.dir_nodes.saturating_sub(1);
        }
        // Nearly always empty: a destroyed node pays nothing for them.
        if !e.stack_dirty.is_empty() {
            e.stack_dirty.retain(|q| *q != n);
        }
        if !e.hit_dirty.is_empty() {
            e.hit_dirty.retain(|q| *q != n);
        }
        if !e.stacks.is_empty() {
            e.stacks.remove(&(n as usize));
        }
        if runs {
            e.runs.forget(n);
        }
        let e = &mut *e;
        // SAFETY: the caller's contract.
        unsafe { crate::motion::forget(&mut e.motion, &mut e.calcs, n) };
        e.siblings.forget(n);
    });
}

/// Intern raw `className` bytes into the per-thread class-list table.
pub(crate) fn intern_classes(bytes: &[u8]) -> ClassListId {
    if bytes.is_empty() {
        return ClassListId::EMPTY;
    }
    ENGINE.with(|e| e.borrow_mut().classes.intern_bytes(bytes))
}

/// Release a previously interned [`ClassListId`].
pub(crate) fn release_classes(id: ClassListId) {
    if id == ClassListId::EMPTY {
        return;
    }
    ENGINE.with(|e| e.borrow_mut().classes.release(id));
}

/// Number of live interned class-list slots (including permanent slot 0): for tests.
pub(crate) fn interned_class_lists() -> usize {
    ENGINE.with(|e| e.borrow().classes.live_slots())
}

/// Number of nodes with pending paint entries in `Engine::paint_pending`: for tests.
pub(crate) fn pending_paint_nodes() -> usize {
    ENGINE.with(|e| e.borrow().paint_pending.len())
}

// ---------------------------------------------------------------------------------------------
// The tree as matching sees it.

/// The layout nodes, for `css-match`. Valid while the restyle pass holds the tree.
struct Tree<'a> {
    siblings: &'a Siblings<*mut Node>,
    classes: &'a [ClassListSlot],
    kind_blooms: &'a [[u64; 4]],
    /// The document root, the parent of every tree's root (`DOC`, read once per tree: matching
    /// asks for parents far more often than a tree is made).
    doc: *mut Node,
    /// Whether any live node currently has a `dir` attribute.
    has_dir: bool,
    /// The node currently being styled in `style_one` (O(1) `ancestor_bloom` fast path).
    current: *mut Node,
    /// Precomputed ancestor bloom for `current`.
    current_bloom: [u64; 4],
}

impl<'a> Tree<'a> {
    fn new(
        siblings: &'a Siblings<*mut Node>,
        classes: &'a [ClassListSlot],
        kind_blooms: &'a [[u64; 4]],
        has_dir: bool,
    ) -> Self {
        Tree {
            siblings,
            classes,
            kind_blooms,
            doc: DOC.with(std::cell::Cell::get),
            has_dir,
            current: std::ptr::null_mut(),
            current_bloom: [0; 4],
        }
    }

    /// With the engine at hand: its document root (`Engine::doc_root`), no thread-local read.
    fn with(
        siblings: &'a Siblings<*mut Node>,
        classes: &'a [ClassListSlot],
        kind_blooms: &'a [[u64; 4]],
        doc: Option<usize>,
        has_dir: bool,
    ) -> Self {
        Tree {
            siblings,
            classes,
            kind_blooms,
            doc: doc.map_or(std::ptr::null_mut(), |d| d as *mut Node),
            has_dir,
            current: std::ptr::null_mut(),
            current_bloom: [0; 4],
        }
    }

    /// With the node currently being styled and its already-computed ancestor bloom.
    fn for_node(
        siblings: &'a Siblings<*mut Node>,
        classes: &'a [ClassListSlot],
        kind_blooms: &'a [[u64; 4]],
        doc: Option<usize>,
        has_dir: bool,
        current: *mut Node,
        current_bloom: [u64; 4],
    ) -> Self {
        Tree {
            siblings,
            classes,
            kind_blooms,
            doc: doc.map_or(std::ptr::null_mut(), |d| d as *mut Node),
            has_dir,
            current,
            current_bloom,
        }
    }
}

impl MatchTree for Tree<'_> {
    type Key = *mut Node;

    fn component(&self, n: *mut Node) -> ComponentId {
        // SAFETY: the restyle pass's contract: live nodes, no other references.
        unsafe { &*n }.css.element.unwrap_or(NO_ELEMENT)
    }

    fn classes(&self, n: *mut Node) -> &[String] {
        // SAFETY: as above; the classes are not changed while matching.
        let id = unsafe { &*n }.css.class_list.index();
        self.classes[id].as_slice()
    }

    fn parent(&self, n: *mut Node) -> Option<*mut Node> {
        // SAFETY: as above.
        let mut p = unsafe { &*n }.parent;
        // A scroll view's anonymous content is not an element: its children are the scroll
        // view's.
        // SAFETY: as above.
        if !p.is_null() && unsafe { &*p }.css.anonymous() {
            p = unsafe { &*p }.parent;
        }
        if p.is_null() {
            // A tree's root is a child of the document root (`<body>`'s place under `<html>`).
            return (!self.doc.is_null() && self.doc != n).then_some(self.doc);
        }
        Some(p)
    }

    fn children(&self, n: *mut Node) -> &[*mut Node] {
        // SAFETY: as above.
        let kids = &unsafe { &*n }.children;
        match kids.as_slice() {
            // SAFETY: as above.
            [only] if unsafe { &**only }.css.anonymous() => &unsafe { &**only }.children,
            _ => kids,
        }
    }

    fn ancestor_bloom(&self, n: *mut Node) -> [u64; 4] {
        if n == self.current {
            return self.current_bloom;
        }
        let mut bloom = [0u64; 4];
        let mut at = self.parent(n);
        while let Some(p) = at {
            // SAFETY: as above.
            let css = &unsafe { &*p }.css;
            bloom = or_bloom(bloom, own_bloom_in(self.kind_blooms, css));
            at = self.parent(p);
        }
        bloom
    }

    fn kind_id(&self, n: *mut Node) -> Option<u32> {
        // SAFETY: as above.
        Some(unsafe { &*n }.css.kind_id)
    }

    fn position(&self, n: *mut Node) -> Position {
        self.siblings.position(self, n)
    }

    fn states(&self, n: *mut Node) -> u16 {
        // SAFETY: as above.
        node_state_bits(&unsafe { &*n }.css)
    }

    fn attributes(&self, n: *mut Node) -> &[(Box<str>, Box<str>)] {
        // SAFETY: as above.
        unsafe { &*n }.css.attrs()
    }

    fn attribute(&self, n: *mut Node, name: &str) -> Option<&str> {
        // SAFETY: as above.
        let css = &unsafe { &*n }.css;
        node_attribute(css, name)
    }

    fn is_rtl(&self, mut n: *mut Node) -> bool {
        if !self.has_dir {
            return false;
        }
        loop {
            // SAFETY: the restyle pass's contract: live nodes, no other references.
            if let Some(d) = unsafe { &*n }.css.dir_hint() {
                return d == css_schema::Direction::Rtl;
            }
            match self.parent(n) {
                Some(p) => n = p,
                None => return false,
            }
        }
    }
}

/// Adjusts the count of live nodes carrying a `dir` attribute (`added`: +1, else -1).
pub(crate) fn dir_attr_count(added: bool) {
    ENGINE.with(|e| {
        let mut e = e.borrow_mut();
        if added {
            e.dir_nodes += 1;
        } else {
            e.dir_nodes = e.dir_nodes.saturating_sub(1);
        }
    });
}

/// The node's props as flags (`nuc_node_set_flags`).
pub(crate) mod flag {
    /// The element takes `disabled` (a `View` given the prop at all; a `TextInput` always): a
    /// control, which is `:enabled` or `:disabled`.
    pub(crate) const CONTROL: u8 = 1;
    pub(crate) const DISABLED: u8 = 2;
    /// A read-only text field (`readOnly`, `editable={false}`).
    pub(crate) const READ_ONLY: u8 = 4;
    pub(crate) const INERT: u8 = 8;
    /// Resolved `dir="auto"` directionality for a `<Text>` or `<TextInput>` (`1` = RTL, `0` = LTR).
    pub(crate) const AUTO_RTL: u8 = 16;
}

/// Every state bit node `css` is in: its host's, and those the engine evaluates.
pub(crate) fn node_state_bits(css: &node::CssNode) -> u16 {
    let field = css.element == Some(css_schema::catalog::component::TEXT_FIELD);
    let control = field || css.flags & flag::CONTROL != 0;
    let disabled = control && css.flags & flag::DISABLED != 0;
    let mut s = u16::from(css.states);
    if css.focus_within() {
        s |= State::FOCUS_WITHIN;
    }
    if disabled {
        s |= State::DISABLED;
    } else if control {
        s |= State::ENABLED;
    }
    if field && !disabled && css.flags & flag::READ_ONLY == 0 {
        s |= State::READ_WRITE;
    }
    s
}

/// The value of node `css`'s attribute `name`: its `data-*` / `aria-*` ones, and the booleans
/// its props reflect (`disabled`, `readonly`, `inert`), which are there, empty, while true.
fn node_attribute<'a>(css: &'a node::CssNode, name: &str) -> Option<&'a str> {
    let reflected = |bit: u8| (css.flags & bit != 0).then_some("");
    match name {
        "disabled" => {
            let field = css.element == Some(css_schema::catalog::component::TEXT_FIELD);
            (field || css.flags & flag::CONTROL != 0)
                .then_some(())
                .and(reflected(flag::DISABLED))
        }
        "readonly" => reflected(flag::READ_ONLY),
        "inert" => reflected(flag::INERT),
        _ => css
            .attrs()
            .iter()
            .find(|(k, _)| &**k == name)
            .map(|(_, v)| &**v),
    }
}

// ---------------------------------------------------------------------------------------------
// Marking.

/// Marks a node to be styled again, and its ancestors as having one below them.
///
/// # Safety
///
/// `n` and its ancestors are live nodes on this thread.
pub(crate) unsafe fn mark(n: *mut Node, subtree: bool) {
    // SAFETY: the caller's contract.
    let node = unsafe { node::at(n) };
    if node.css.restyle() && (!subtree || node.css.subtree()) {
        let p = node.parent;
        // SAFETY: as above.
        if p.is_null() || unsafe { node::at(p) }.css.below() {
            return;
        }
    }
    node.css.set_restyle(true);
    if subtree {
        node.css.set_subtree(true);
    }
    let mut p = node.parent;
    while !p.is_null() {
        // SAFETY: as above.
        let up = unsafe { node::at(p) };
        if up.css.below() {
            break;
        }
        up.css.set_below(true);
        p = up.parent;
    }
}

/// After a node's classes changed from `old`: when no rule reads an added or removed class on
/// another node (`Sheet::class_read_by_others`), the node alone is matched again (what it hands
/// down reaches its children through the restyle); otherwise as [`classes_changed`].
///
/// # Safety
///
/// As [`classes_changed`].
pub(crate) unsafe fn classes_changed_from(n: *mut Node, old_id: &ClassListId) {
    // SAFETY: the caller's contract.
    unsafe { mark(n, false) };
    // A node outside any tree (one being built) reaches nothing else.
    // SAFETY: as above.
    if unsafe { isolated(n) } {
        return;
    }
    // SAFETY: as above.
    let new_idx = unsafe { node::at(n) }.css.class_list.index();
    let old_idx = old_id.index();
    let changed = ENGINE.with(|e| {
        let e = e.borrow();
        let Some(sheet) = e.sheet.as_ref() else {
            return None;
        };
        let old = e.classes.get_by_index(old_idx);
        let new = e.classes.get_by_index(new_idx);
        let differ = |a: &[String], b: &[String]| {
            a.iter()
                .filter(|c| !b.contains(c))
                .any(|c| sheet.class_read_by_others(c))
        };
        if !differ(old, new) && !differ(new, old) {
            return None;
        }
        Some(
            old.iter()
                .filter(|c| !new.contains(c))
                .chain(new.iter().filter(|c| !old.contains(c)))
                .cloned()
                .collect::<Vec<String>>(),
        )
    });
    if let Some(changed) = changed {
        // SAFETY: as above.
        unsafe {
            invalidate(n, Change::Classes(&changed));
            mark_has_anchors(n, reads().is_some_and(|r| r.children));
        }
    }
}

/// What changed on a node, for [`invalidate`].
enum Change<'a> {
    States(u16),
    Classes(&'a [String]),
    Attribute(&'a str),
}

/// Whether a node has no parent and no children: a change on it reaches no other node.
///
/// # Safety
///
/// `n` is live, on this thread.
unsafe fn isolated(n: *mut Node) -> bool {
    // SAFETY: the caller's contract.
    let node = unsafe { node::at(n) };
    node.parent.is_null() && node.children.is_empty()
}

/// Marks what the sheet's invalidation entries (`css_match::Invalidation`) for `change` reach from node `n`: the
/// nodes in reach that can be each entry's subject. An entry whose reading compound `n` can't be is skipped.
///
/// # Safety
///
/// As [`mark`], for `n`, its subtree, its siblings and theirs.
unsafe fn invalidate(n: *mut Node, change: Change<'_>) {
    ENGINE.with(|e| {
        let e = e.borrow();
        let Some(sheet) = e.sheet.as_ref() else {
            return;
        };
        let ix = sheet.invalidation();
        let mut done: Vec<(css_match::Reach, &css_match::Req)> = Vec::new();
        let entries: Box<dyn Iterator<Item = &css_match::Entry>> = match change {
            Change::States(bits) => Box::new(ix.states(bits)),
            Change::Classes(classes) => Box::new(classes.iter().flat_map(|c| ix.class(c))),
            Change::Attribute(name) => Box::new(ix.attribute(name).iter()),
        };
        for entry in entries {
            // SAFETY: the caller's contract; marking doesn't touch the engine's state.
            unsafe {
                apply_entry(
                    n,
                    entry,
                    &mut done,
                    &e.siblings,
                    e.classes.slots(),
                    &e.kind_blooms,
                    e.dir_nodes > 0,
                )
            };
        }
    });
}

/// Whether node `k` can be the compound `r`.
///
/// # Safety
///
/// `k` is live, on this thread.
unsafe fn fits(k: *mut Node, r: &css_match::Req, classes: &[ClassListSlot]) -> bool {
    // SAFETY: the caller's contract.
    let css = &unsafe { node::at(k) }.css;
    !css.anonymous()
        && r.fits(
            css.element.unwrap_or(NO_ELEMENT),
            classes[css.class_list.index()].as_slice(),
            css.attrs(),
        )
}

/// One entry of [`invalidate`]; `done` keeps the reaches already marked.
///
/// # Safety
///
/// As [`invalidate`].
unsafe fn apply_entry<'a>(
    n: *mut Node,
    entry: &'a css_match::Entry,
    done: &mut Vec<(css_match::Reach, &'a css_match::Req)>,
    siblings: &Siblings<*mut Node>,
    classes: &[ClassListSlot],
    kind_blooms: &[[u64; 4]],
    has_dir: bool,
) {
    // SAFETY: the caller's contract.
    unsafe {
        if !fits(n, &entry.reader, classes) || done.contains(&(entry.reach, &entry.subject)) {
            return;
        }
        done.push((entry.reach, &entry.subject));
        match entry.reach {
            css_match::Reach::Own => mark(n, false),
            css_match::Reach::Subtree => mark_below(n, &entry.subject, classes),
            css_match::Reach::Siblings { next, subtree } => {
                let tree = Tree::new(siblings, classes, kind_blooms, has_dir);
                let Some(p) = tree.parent(n) else { return };
                let kids = tree.children(p);
                let Some(i) = kids.iter().position(|k| *k == n) else { return };
                for &s in &kids[i + 1..] {
                    if fits(s, &entry.subject, classes) {
                        mark(s, false);
                    }
                    if subtree {
                        mark_below(s, &entry.subject, classes);
                    }
                    if next {
                        break;
                    }
                }
            }
            css_match::Reach::Wide => {
                mark(n, true);
                let parent = node::at(n).parent;
                if !parent.is_null() {
                    let mut i = 0;
                    while let Some(&s) = node::at(parent).children.get(i) {
                        mark(s, true);
                        i += 1;
                    }
                }
            }
        }
    }
}

/// Marks the nodes below `n` that can be the subject `r`: all of them at once when it asks nothing.
///
/// # Safety
///
/// As [`mark`], for `n` and its subtree.
unsafe fn mark_below(n: *mut Node, r: &css_match::Req, classes: &[ClassListSlot]) {
    // SAFETY: the caller's contract.
    unsafe {
        if r.is_any() {
            let mut i = 0;
            while let Some(&c) = node::at(n).children.get(i) {
                mark(c, true);
                i += 1;
            }
            return;
        }
        mark_below_matching(n, r, classes);
    }
}

/// Recursive helper for [`mark_below`] when `r` filters descendants.
///
/// # Safety
///
/// As [`mark_below`].
unsafe fn mark_below_matching(n: *mut Node, r: &css_match::Req, classes: &[ClassListSlot]) {
    // SAFETY: the caller's contract.
    unsafe {
        let mut i = 0;
        while let Some(&k) = node::at(n).children.get(i) {
            if fits(k, r, classes) {
                mark(k, false);
            }
            mark_below_matching(k, r, classes);
            i += 1;
        }
    }
}

/// The anchors of `:has()` a change on `n` can reach: its ancestors (when `children`: some rule
/// reads children), and with `:has(+ …)` / `:has(~ …)` the siblings before `n` and before each
/// ancestor. They are matched again; their reader bits decide what they reach in turn.
///
/// # Safety
///
/// As [`mark`].
unsafe fn mark_has_anchors(n: *mut Node, children: bool) {
    let siblings = reads().is_some_and(|r| r.class_later || r.class_later_far);
    if !children && !siblings {
        return;
    }
    // SAFETY: the caller's contract.
    unsafe {
        let mut at = n;
        while !node::at(at).parent.is_null() {
            let p = node::at(at).parent;
            if siblings {
                let mut i = 0;
                while let Some(&s) = node::at(p).children.get(i) {
                    if s == at {
                        break;
                    }
                    mark(s, false);
                    i += 1;
                }
            }
            if children {
                mark(p, false);
            }
            at = p;
        }
    }
}

/// After a node's classes or element changed: the node and its subtree (descendant
/// combinators), its siblings and theirs when rules read siblings, its ancestors when rules read
/// children (`:has()`, `:empty`).
///
/// # Safety
///
/// As [`mark`], for the node, its siblings and ancestors.
pub(crate) unsafe fn classes_changed(n: *mut Node) {
    // SAFETY: the caller's contract.
    unsafe {
        mark(n, true);
        let parent = node::at(n).parent;
        if parent.is_null() {
            return;
        }
        let Some(reads) = reads() else { return };
        if reads.siblings {
            // `+`, `~` and `:nth-child(… of S)` read the siblings before a node: a change of
            // `n` reaches the ones after it. Only what reads the siblings after a node
            // (`:has(+ .b)`, `:nth-last-child(… of S)`) reaches the ones before.
            let len = node::at(parent).children.len();
            let i = node::at(parent).children.iter().position(|c| *c == n);
            let from = match i {
                Some(_) if reads.class_later_far => 0,
                Some(i) if reads.class_later => i.saturating_sub(1),
                Some(i) => i + 1,
                None => 0,
            };
            for k in from..len {
                let s = node::at(parent).children[k];
                if s != n {
                    mark(s, reads.siblings_above);
                }
            }
        }
        if reads.children {
            let mut p = parent;
            while !p.is_null() {
                mark(p, false);
                p = node::at(p).parent;
            }
        }
    }
}

/// After a node's attribute `name` changed: as a class change, by whether a rule reads the
/// attribute on another node than its subject.
///
/// # Safety
///
/// As [`classes_changed`].
pub(crate) unsafe fn attribute_changed(n: *mut Node, name: &str) {
    let is_dir = name == "dir";
    let local = ENGINE.with(|e| {
        e.borrow()
            .sheet
            .as_ref()
            .is_none_or(|sheet| !sheet.attribute_read_by_others(name))
    });
    // SAFETY: the caller's contract.
    unsafe {
        mark(n, is_dir);
        if local {
            return;
        }
        invalidate(n, Change::Attribute(name));
        mark_has_anchors(n, reads().is_some_and(|r| r.children));
    }
}

/// After a node's flags changed from `old`: the state bits they decide, and the attributes they
/// reflect.
///
/// # Safety
///
/// As [`classes_changed`].
pub(crate) unsafe fn flags_changed(n: *mut Node, old: u8) {
    // SAFETY: the caller's contract.
    let css = &mut unsafe { node::at(n) }.css;
    let now = css.flags;
    let after = node_state_bits(css);
    css.flags = old;
    let before = node_state_bits(css);
    css.flags = now;
    // SAFETY: as above.
    unsafe {
        if before != after {
            states_changed(n, before ^ after);
        }
        for (bit, name) in [(flag::DISABLED, "disabled"), (flag::READ_ONLY, "readonly"), (flag::INERT, "inert")] {
            if (old ^ now) & (bit | flag::CONTROL) != 0 {
                attribute_changed(n, name);
            }
        }
        if (old ^ now) & flag::AUTO_RTL != 0 {
            if is_document_root(n) {
                document_changed();
            } else {
                attribute_changed(n, "dir");
            }
        }
    }
}

/// What a stylesheet's selectors read of the tree's structure: which nodes a change of classes
/// or of a child list can reach.
#[derive(Clone, Copy, Debug, Default)]
struct Reads {
    /// `+` or `~`, a `:has()` argument starting with one, `:nth-child(… of S)`: a node's classes
    /// decide how its siblings match.
    siblings: bool,
    /// One of those on a compound above the subject: the siblings' subtrees too.
    siblings_above: bool,
    /// Positions (`:first-child`, `:nth-child()`, `-of-type`…): a child list change moves them.
    positions: bool,
    /// Positions on a compound above the subject: the children's subtrees too.
    positions_above: bool,
    /// What rules read of the siblings after a node, by how far an insertion or removal reaches
    /// back: `later`, the sibling just before (`:last-child`, `:only-child`, `:has(+ .b)`);
    /// `later_type`, the one of the same element before (`:last-of-type`, `:only-of-type`);
    /// `later_far`, every sibling before (`:nth-last-child()`, `:nth-last-of-type()`,
    /// `:has(~ .b)`).
    later: bool,
    later_type: bool,
    later_far: bool,
    /// What rules read of the classes of the siblings after a node, for a class change: the one
    /// just after (`:has(+ .b)`), or any after (`:has(~ .b)`, `:nth-last-child(… of S)`).
    class_later: bool,
    class_later_far: bool,
    /// Children (`:has()`, `:empty`): a child list change reaches the parent and its ancestors.
    children: bool,
    /// Every state bit a selector names anywhere (`:active`, `:hover`, `:focus`…): which native
    /// observers a view needs.
    states: u16,
    /// A `@container` condition reads the viewport (a viewport unit, or a container unit the
    /// small viewport stands in for): a new viewport restyles.
    viewport_in_containers: bool,
    /// A `@container` condition has a `style()` query (which, by index: `Engine::style_conditions`).
    style_queries: bool,
    /// A declaration is `revert` or `revert-layer` (a custom property's too): only then does the
    /// cascade keep where each declaration comes from.
    rolls_back: bool,
    /// A rule declares `color-scheme`: only then can a node's used scheme differ from the
    /// preference, and its declarations are looked through for it.
    color_scheme: bool,
    /// A rule declares `direction`: only then can a node's direction differ from its parent's
    /// without a `dir` attribute.
    direction: bool,
    /// A rule has a complex combinator (` `, `>`, `+`, `~`): only then does `walk()` need to
    /// propagate ancestor bloom filters.
    complex: bool,
    /// A rule declares a direction-dependent flow-relative property (or names one in
    /// `transition-property`): only then are declarations canonicalized before rollback/resolve.
    logical: bool,
}

/// Which `@container` conditions of a stylesheet have a `style()` query, by index.
fn style_conditions(sheet: &css_schema::StyleSheet) -> Vec<bool> {
    sheet
        .containers
        .iter()
        .map(|c| {
            c.queries
                .iter()
                .any(|q| css_match::query_reads_style(&q.condition))
        })
        .collect()
}

impl Reads {
    fn of(sheet: &css_schema::StyleSheet, style_conds: &[bool]) -> Reads {
        let mut r = Reads::default();
        for rule in &sheet.rules {
            r.selector(&rule.selector, true);
            let need_decls = !(r.color_scheme && r.direction && r.logical && r.rolls_back);
            if need_decls {
                for d in &rule.decls {
                    let Some(d) = d.known() else { continue };
                    let prop = d.prop();
                    if prop == css_schema::StyleProp::ColorScheme {
                        r.color_scheme = true;
                    } else if prop == css_schema::StyleProp::Direction {
                        r.direction = true;
                    }
                    if !r.logical && d.has_logical() {
                        r.logical = true;
                    }
                    if !r.rolls_back
                        && matches!(
                            d,
                            Decl::Wide(
                                _,
                                css_schema::CssWide::Revert | css_schema::CssWide::RevertLayer
                            )
                        )
                    {
                        r.rolls_back = true;
                    }
                }
            }
            if !r.rolls_back {
                r.rolls_back = rule.custom.iter().any(|c| match c.value.as_slice() {
                    [css_schema::Component::Ident(k)] => matches!(
                        css_schema::CssWide::from_name(&k.to_ascii_lowercase()),
                        Some(css_schema::CssWide::Revert | css_schema::CssWide::RevertLayer)
                    ),
                    _ => false,
                });
            }
        }
        r.viewport_in_containers = sheet
            .containers
            .iter()
            .flat_map(|c| &c.queries)
            .any(|q| css_match::query_reads_viewport(&q.condition));
        r.style_queries = style_conds.contains(&true);
        r
    }

    fn selector(&mut self, s: &css_schema::Selector, subject: bool) {
        use css_schema::Combinator;
        if !s.rest.is_empty() {
            self.complex = true;
        }
        self.compound(&s.subject, subject);
        for (i, (comb, c)) in s.rest.iter().enumerate() {
            if matches!(comb, Combinator::Next | Combinator::Later) {
                self.siblings = true;
                if i > 0 || !subject {
                    self.siblings_above = true;
                }
            }
            self.compound(c, false);
        }
    }

    fn compound(&mut self, c: &css_schema::Compound, subject: bool) {
        use css_schema::{Combinator, Pseudo};
        self.states |= c.states;
        for p in c.pseudo.iter().filter_map(|p| p.known()) {
            let position = |r: &mut Reads| {
                r.positions = true;
                r.positions_above |= !subject;
            };
            match p {
                Pseudo::FirstChild | Pseudo::FirstOfType => position(self),
                Pseudo::LastChild | Pseudo::OnlyChild => {
                    position(self);
                    self.later = true;
                }
                Pseudo::LastOfType | Pseudo::OnlyOfType => {
                    position(self);
                    self.later_type = true;
                }
                Pseudo::NthChild(n) | Pseudo::NthOfType(n) => {
                    position(self);
                    self.nth_of(n, subject);
                }
                Pseudo::NthLastChild(n) | Pseudo::NthLastOfType(n) => {
                    position(self);
                    self.later_far = true;
                    self.class_later_far |= n.of.is_some();
                    self.nth_of(n, subject);
                }
                Pseudo::Empty => self.children = true,
                Pseudo::Not(list) | Pseudo::Is(list) | Pseudo::Where(list) => {
                    for s in list {
                        self.selector(s, subject);
                    }
                }
                Pseudo::Has(list) => {
                    self.children = true;
                    for rel in list {
                        if matches!(rel.combinator, Combinator::Next | Combinator::Later) {
                            self.siblings = true;
                            self.siblings_above |= !subject;
                            // `:has(+ .b)` reads the next sibling; `~`, or a sibling combinator
                            // further in, reads past it.
                            let far = rel.combinator == Combinator::Later
                                || rel.selector.rest.iter().any(|(k, _)| {
                                    matches!(k, Combinator::Next | Combinator::Later)
                                });
                            if far {
                                self.later_far = true;
                                self.class_later_far = true;
                            } else {
                                self.later = true;
                                self.class_later = true;
                            }
                        }
                        self.selector(&rel.selector, false);
                    }
                }
                Pseudo::Part(_) | Pseudo::Attr(_) | Pseudo::Dir(_) => {}
            }
        }
    }

    fn nth_of(&mut self, n: &css_schema::Nth, subject: bool) {
        if let Some(list) = &n.of {
            self.siblings = true;
            self.siblings_above |= !subject;
            for s in list {
                self.selector(s, false);
            }
        }
    }
}

/// The state bits rules can read on node `n` as it is now (its element and classes): which
/// native observers its view needs (0 without a stylesheet).
///
/// # Safety
///
/// `n` is live, on this thread.
pub(crate) unsafe fn node_states(n: *mut Node) -> u16 {
    // SAFETY: the caller's contract.
    let node = unsafe { node::at(n) };
    let states = ENGINE.with(|e| node_states_in(&mut e.borrow_mut(), &node.css));
    // JS attaches native `:active` / `:hover` observers immediately when this mask has those bits
    // on a `View` (`BOX`), so mark the node tracked to avoid queueing a duplicate host call.
    if node.css.element == Some(css_schema::catalog::component::BOX)
        && states & (State::PRESSED | State::HOVER) != 0
    {
        node.css.set(node::CssNode::STATE_TRACKED, true);
    }
    states
}

/// [`node_states`] with the engine at hand.
pub(crate) fn node_states_in(e: &mut Engine, css: &node::CssNode) -> u16 {
    let Some(sheet) = e.sheet.as_ref() else {
        return 0;
    };
    let at = css.kind_id as usize;
    if let Some(Some(s)) = e.kind_states.get(at) {
        return *s;
    }
    let classes = e.classes.get(&css.class_list);
    let s = sheet.states_of(css.element.unwrap_or(NO_ELEMENT), classes);
    if e.kind_states.len() <= at {
        e.kind_states.resize(at + 1, None);
    }
    e.kind_states[at] = Some(s);
    s
}

/// What a run with no declarations of its own would be styled with inside the text `node`: what a text's runs
/// are compared with (`crate::runs`).
pub(crate) fn run_base(e: &Engine, node: &Node, inherited: &css_paint::Inherited) -> PaintList {
    let lens = Lens::new(e.rem(), &e.units).with_em(node.css.em);
    css_paint::compute(css_paint::NodeKind::Run, &[], inherited, &css_paint::PaintEnv { lens }).0
}

/// Every state bit the stylesheet's selectors name (0 without a stylesheet).
pub(crate) fn sheet_states() -> u16 {
    reads().map_or(0, |r| r.states)
}

fn reads() -> Option<Reads> {
    ENGINE.with(|e| {
        let e = e.borrow();
        e.sheet.as_ref().map(|_| e.reads)
    })
}

/// After a node's states changed (`changed`: the bits that flipped), by what the sheet's rules
/// read of states (`css-match`'s `StateReads`).
///
/// # Safety
///
/// As [`classes_changed`].
pub(crate) unsafe fn states_changed(n: *mut Node, changed: u16) {
    let reads = ENGINE.with(|e| e.borrow().sheet.as_ref().map(|s| s.complex().states));
    // SAFETY: the caller's contract.
    unsafe {
        // The node's own state rules are applied per node: it is always styled again.
        mark(n, false);
        let Some(reads) = reads else { return };
        if changed & reads.other != 0 {
            invalidate(n, Change::States(changed));
        }
        if changed & reads.has != 0 {
            mark_has_anchors(n, true);
        }
    }
}

/// After a parent's children changed at `at` (the index of an inserted child, or the one a
/// removed child had; `child` is that child): `:empty` and `:has()` can change for the parent and
/// its ancestors; positions and sibling combinators for the children from `at` on, and before it
/// as far as rules read later siblings (`Reads::later`); and for their subtrees when such a
/// condition is above a selector's subject.
///
/// # Safety
///
/// As [`mark`], for the parent, its children and ancestors.
pub(crate) unsafe fn children_changed(parent: *mut Node, at: usize, child: *mut Node) {
    // The list's sibling index is stale unless a child was appended at the end; selectors see a
    // scroll view's anonymous content's children as the scroll view's, so that list is the scroll
    // view's.
    // SAFETY: the caller's contract.
    let (owner, appended) = unsafe {
        let p = node::at(parent);
        let c = node::at(child);
        let owner = if p.css.anonymous() && !p.parent.is_null() {
            p.parent
        } else {
            parent
        };
        let appended = c.parent == parent
            && at + 1 == p.children.len()
            && !c.css.anonymous()
            && !(p.children.len() == 2 && node::at(p.children[0]).css.anonymous());
        (owner, appended)
    };
    let reads = ENGINE.with(|e| {
        let mut e = e.borrow_mut();
        if appended {
            e.siblings.appended(parent);
            if owner != parent {
                e.siblings.appended(owner);
            }
        } else {
            e.siblings.forget(parent);
            if owner != parent {
                e.siblings.forget(owner);
            }
        }
        // Nothing of stacking to keep when no node has stacking state, the parent takes presses and the child left
        // (a tree being torn down pays nothing more for it).
        // SAFETY: the caller's contract.
        let skip = e.stacks.is_empty() && unsafe { !node::at(parent).css.off() && node::at(child).parent != parent };
        if !skip {
            // SAFETY: the caller's contract.
            unsafe { crate::stacking::children_changed(&mut e, parent, child) };
        }
        e.sheet.as_ref().map(|_| e.reads)
    });
    let Some(reads) = reads else { return };
    // SAFETY: the caller's contract.
    unsafe {
        if reads.children {
            let mut p = parent;
            while !p.is_null() {
                mark(p, false);
                p = node::at(p).parent;
            }
        }
        if reads.positions || reads.siblings {
            // Positions and `+`, `~`, `:nth-child(… of S)` read what is before a node: an
            // insertion or removal at `at` reaches the children from `at` on. What reads the
            // siblings after a node reaches back (see `Reads::later`).
            let subtree = reads.positions_above || reads.siblings_above;
            let len = node::at(parent).children.len();
            let at = at.min(len);
            let child_at = |i: usize| node::at(parent).children[i];
            let from = if reads.later_far { 0 } else { at };
            let parent_node = node::at(parent);
            let parent_covers = from == 0
                && subtree
                && parent_node.css.restyle()
                && parent_node.css.subtree()
                && (parent_node.parent.is_null() || node::at(parent_node.parent).css.below());
            if !parent_covers {
                for i in from..len {
                    mark(child_at(i), subtree);
                }
            }
            if from > 0 {
                // The engine has no text nodes between elements: the previous element is the
                // previous child.
                if reads.later {
                    mark(child_at(from - 1), subtree);
                }
                if reads.later_type {
                    let element = node::at(child).css.element;
                    if let Some(i) = (0..from)
                        .rev()
                        .find(|i| node::at(child_at(*i)).css.element == element)
                    {
                        mark(child_at(i), subtree);
                    }
                }
            }
        }
    }
}

/// Recomputes whether each ancestor of `n` has the focus on it or below it, and marks those
/// whose `:focus-within` flipped.
///
/// # Safety
///
/// As [`mark`].
pub(crate) unsafe fn focus_changed(n: *mut Node) {
    // SAFETY: the caller's contract.
    unsafe {
        let mut at = n;
        while !at.is_null() {
            let node = node::at(at);
            let within = u16::from(node.css.states) & State::FOCUSED != 0
                || node.children.iter().any(|c| {
                    let c = &node::at(*c).css;
                    c.focus_within()
                });
            if within != node.css.focus_within() {
                node.css.set_focus_within(within);
                states_changed(at, State::FOCUS_WITHIN);
            }
            at = node.parent;
        }
    }
}

// ---------------------------------------------------------------------------------------------
// The restyle pass.

/// What a node hands its children.
struct Inherited {
    /// Identifies the context below (`CssNode::style_id`): equal ids hand down equal values.
    id: u64,
    /// The ancestor filter of the nodes below (`MatchTree::ancestor_bloom`).
    bloom: [u64; 4],
    /// Pass-local interned id for `bloom` (`0` for `[0; 4]`).
    bloom_id: u32,
    vars: Vars,
    /// Its computed font size, in pt: the children's `em` before their own `font-size`.
    em: f32,
    /// Its visual inheritance (text styles, colors).
    paint: Rc<css_paint::Inherited>,
    /// Its custom properties or an ancestor's changed in this pass, and the stylesheet has
    /// `style()` queries: the nodes below that read one are styled again.
    vars_changed: bool,
}

/// Styles every node under `root` that is marked, before a layout of it.
///
/// # Safety
///
/// `root` and every node below it are live, on this thread, with no other references.
pub(crate) unsafe fn restyle(root: *mut Node) {
    crate::trace::span!(crate::trace::Phase::Restyle);
    let (has_tracked, has_paint) = ENGINE.with(|e| {
        let mut e = e.borrow_mut();
        if e.sheet.is_none() {
            return (!e.track_queue.is_empty(), !e.paint_queue.is_empty());
        }
        let e = &mut *e;
        e.share.clear();
        e.bloom_intern.clear();
        e.bloom_next_id = 1;
        e.complex_excluded.clear();
        e.pre_share.clear();
        e.vars_compared = None;
        e.motion.begin_pass();
        // Above the root: the registered custom properties at their initial values (CSS
        // Properties and Values API 1 §2.4), which the root inherits as any node does.
        let dark = e.media.dark;
        let vars = match &e.top_vars {
            Some((d, vars)) if *d == dark => vars.clone(),
            _ => {
                let registered = e
                    .sheet
                    .as_ref()
                    .map_or(&[][..], |s| &s.stylesheet().properties);
                let vars = css_vars::compute::<CustomDecl>(None, &[], registered, dark);
                e.top_vars = Some((dark, vars.clone()));
                vars
            }
        };
        let top = Inherited {
            id: 0,
            bloom: [0; 4],
            bloom_id: 0,
            vars,
            em: e.rf(),
            paint: e.root_paint(),
            vars_changed: false,
        };
        // The document root first, then the tree below it: what it computes, every tree
        // inherits; when that changed (a class on it, `font-size` for `rem`), the whole tree is
        // styled again.
        let doc = e.doc_root.map(|d| d as *mut Node);
        match doc {
            Some(d) if d != root => {
                // SAFETY: the engine's own node, in no tree; the caller's contract for the rest.
                let before = (unsafe { node::at(d) }.css.style_id, e.rem());
                unsafe { walk(e, d, &top, Force::None) };
                let node = unsafe { node::at(d) };
                e.rem = node.css.em;
                let doc_bloom = own_bloom_in(&e.kind_blooms, &node.css);
                let doc_bloom_id = e.intern_bloom(doc_bloom);
                let here = Inherited {
                    id: node.css.style_id,
                    bloom: doc_bloom,
                    bloom_id: doc_bloom_id,
                    vars: node.css.vars.clone(),
                    em: node.css.em,
                    paint: node
                        .css
                        .paint_inherited
                        .clone()
                        .unwrap_or_else(|| Rc::clone(&top.paint)),
                    vars_changed: false,
                };
                let force = if (node.css.style_id, e.rem()) == before {
                    Force::None
                } else {
                    Force::Subtree
                };
                unsafe { walk(e, root, &here, force) };
            }
            _ => {
                // SAFETY: the caller's contract.
                unsafe { walk(e, root, &top, Force::None) };
                if doc == Some(root) {
                    // SAFETY: as above.
                    e.rem = unsafe { node::at(root) }.css.em;
                }
            }
        }
        e.reads_env |= css_values::take_env_read();
        // SAFETY: as above.
        unsafe {
            crate::stacking::flush(e);
            crate::stacking::flush_hits(e);
            crate::runs::flush(e);
        }
        (!e.track_queue.is_empty(), !e.paint_queue.is_empty())
    });
    // SAFETY: the caller's contract.
    unsafe {
        if has_tracked {
            deliver_tracked();
        }
        if has_paint {
            deliver_queued();
        }
        crate::motion::reschedule();
    }
}

/// # Safety
///
/// As [`restyle`].
unsafe fn walk(e: &mut Engine, n: *mut Node, parent: &Inherited, force: Force) {
    // SAFETY: the caller's contract.
    let node = unsafe { node::at(n) };
    let stale = node.css.generation != e.generation;
    // A `style()` query reads an ancestor's custom properties, which may have changed above.
    let due = force != Force::None
        || stale
        || node.css.restyle()
        || (parent.vars_changed && node.css.reads_style_queries());
    // A whole subtree to restyle (a marked subtree, a new generation) reaches every level below;
    // a change of what this node hands down reaches its children, which decide for theirs.
    let subtree = force == Force::Subtree || node.css.subtree() || stale;
    let mut inherited = false;
    let mut inheritors = false;
    let mut vars_changed = parent.vars_changed;
    // The node's match of a compound left of a subject that reads children changed: what such
    // rules reach from it is styled again.
    let mut reached = false;
    if due {
        let before = (node.css.computed.as_ref().map(Rc::as_ptr), node.css.order());
        let stack_before = crate::stacking::inputs(node);
        let vars_before = e.reads.style_queries.then(|| node.css.vars.clone());
        // SAFETY: as above.
        inherited = unsafe { style_one(e, n, parent) };
        // A key frame's keyword joined or left its cascade in this style change (an animation
        // of its layout started, or stopped): cascaded once more, with it or without. The
        // second pass computes the same key frames at the same time and asks for no third.
        // SAFETY: as above.
        let again = unsafe { node::at(n) }
            .css
            .motion_mut()
            .is_some_and(|m| std::mem::take(&mut m.overrides_due));
        if again {
            // SAFETY: as above.
            unsafe {
                crate::motion::settle(&mut node::at(n).css);
                inherited |= style_one(e, n, parent);
                if let Some(m) = node::at(n).css.motion_mut() {
                    m.overrides_due = false;
                }
                crate::motion::settle(&mut node::at(n).css);
            }
        }
        // SAFETY: as above.
        let node = unsafe { node::at(n) };
        if (node.css.computed.as_ref().map(Rc::as_ptr), node.css.order()) != before {
            // SAFETY: as above.
            inheritors = unsafe { mark_inheritors(n) };
            // SAFETY: as above.
            unsafe { crate::stacking::inputs_changed(e, n, stack_before) };
        }
        vars_changed |= vars_before.is_some_and(|v| v != node.css.vars);
        if e.state_tracker.is_some()
            && e.reads.states & (State::PRESSED | State::HOVER) != 0
            && !node.css.state_tracked()
            && !node.css.track_queued()
            && !node.css.values_only()
            && node.css.element == Some(css_schema::catalog::component::BOX)
            && node_states_in(e, &node.css) & (State::PRESSED | State::HOVER) != 0
        {
            node.css.set(node::CssNode::TRACK_QUEUED, true);
            e.track_queue.push(n);
        }
        // SAFETY: as above.
        if unsafe { readers_changed(e, n) } && !stale {
            reached = true;
        }
    }
    let subtree = subtree || reached;
    // SAFETY: as above.
    let node = unsafe { node::at(n) };
    let go_down = subtree || inherited || inheritors || node.css.below() || vars_changed;
    node.css.clear_restyle_flags();
    node.css.generation = e.generation;
    if !go_down {
        return;
    }
    let (bloom, bloom_id) = if e.reads.complex {
        let b = or_bloom(parent.bloom, own_bloom_in(&e.kind_blooms, &node.css));
        let bid = if b == parent.bloom {
            parent.bloom_id
        } else {
            e.intern_bloom(b)
        };
        (b, bid)
    } else {
        ([0; 4], 0)
    };
    let here = Inherited {
        id: node.css.style_id,
        bloom,
        bloom_id,
        vars: node.css.vars.clone(),
        em: node.css.em,
        paint: node
            .css
            .paint_inherited
            .clone()
            .unwrap_or_else(|| Rc::clone(&parent.paint)),
        vars_changed,
    };
    let next = if subtree {
        Force::Subtree
    } else if inherited {
        Force::One
    } else {
        Force::None
    };
    let mut i = 0;
    // The child list does not change during a restyle; read it at each step so no `&Node` lives
    // across the recursive call.
    // SAFETY: as above.
    while let Some(&child) = unsafe { node::at(n) }.children.get(i) {
        // SAFETY: as above.
        unsafe { walk(e, child, &here, next) };
        i += 1;
    }
}

/// Recomputes which of the stylesheet's reader compounds (`css_match::ComplexIndex::readers`:
/// `.card:has(.on)` in `.card:has(.on) .title`) node `n` matches. When that changed, a rule with
/// such a compound may now match differently below `n` or after it: its later siblings are marked
/// with their subtrees here, and the caller restyles `n`'s subtree. Whether it changed.
///
/// A change inside `n`'s subtree or among its siblings marks `n` (`classes_changed`,
/// `states_changed`, `children_changed`, by what rules read of children), so its reader compounds
/// are matched again whenever they can change.
///
/// # Safety
///
/// As [`restyle`]; `n`'s later siblings are not walked yet in this pass.
unsafe fn readers_changed(e: &mut Engine, n: *mut Node) -> bool {
    let mut bits = std::mem::take(&mut e.reader_scratch);
    let changed = {
        let Some(sheet) = e.sheet.as_ref() else {
            return false;
        };
        let readers = &sheet.complex().readers;
        if readers.is_empty() {
            return false;
        }
        let tree = Tree::with(
            &e.siblings,
            e.classes.slots(),
            &e.kind_blooms,
            e.doc_root,
            e.dir_nodes > 0,
        );
        css_match::Matcher::new(&tree).reader_bits_into(sheet.stylesheet(), readers, n, &mut bits);
        // SAFETY: the caller's contract.
        let node = unsafe { node::at(n) };
        let next: &[u64] = if bits.iter().all(|&w| w == 0) {
            &[]
        } else {
            &bits
        };
        let changed = node.css.reader_bits() != next;
        if changed {
            node.css.set_reader_bits(next);
        }
        changed
    };
    e.reader_scratch = bits;
    if !changed {
        return false;
    }
    let tree = Tree::with(
        &e.siblings,
        e.classes.slots(),
        &e.kind_blooms,
        e.doc_root,
        e.dir_nodes > 0,
    );
    // Its later siblings (`.a:has(.b) ~ .x`), through a scroll view's anonymous content as
    // selectors see it; they are walked after `n`, so the flags are enough.
    let parent = tree.parent(n);
    if let Some(p) = parent {
        let kids = tree.children(p);
        if let Some(i) = kids.iter().position(|k| *k == n) {
            for k in &kids[i + 1..] {
                // SAFETY: as above.
                let s = unsafe { node::at(*k) };
                s.css.set_restyle(true);
                s.css.set_subtree(true);
            }
        }
    }
    true
}

/// After a node's own style changed: marks its children whose style takes a value of it
/// (`inherit` on a property that doesn't inherit), through a scroll view's anonymous content.
/// Whether it marked any.
///
/// # Safety
///
/// As [`restyle`].
unsafe fn mark_inheritors(n: *mut Node) -> bool {
    let mut any = false;
    let mut i = 0;
    // SAFETY: the caller's contract.
    while let Some(&c) = unsafe { node::at(n) }.children.get(i) {
        // SAFETY: as above.
        if unsafe { node::at(c) }.css.anonymous() {
            let mut j = 0;
            let mut marked = false;
            // SAFETY: as above.
            while let Some(&cc) = unsafe { node::at(c) }.children.get(j) {
                // SAFETY: as above.
                let grandchild = unsafe { node::at(cc) };
                if grandchild.css.inherits_layout() {
                    grandchild.css.set_restyle(true);
                    marked = true;
                }
                j += 1;
            }
            if marked {
                // SAFETY: as above.
                unsafe { node::at(c) }.css.set_below(true);
                any = true;
            }
        } else {
            // SAFETY: as above.
            let child = unsafe { node::at(c) };
            if child.css.inherits_layout() {
                child.css.set_restyle(true);
                any = true;
            }
        }
        i += 1;
    }
    any
}

/// Why a node is styled again from above.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Force {
    None,
    /// What its parent hands down changed: this node, and below it only what that changes.
    One,
    /// Its whole subtree.
    Subtree,
}

/// Reusable buffers for one node's cascade (`style_one`), kept on [`Engine`] to avoid
/// per-node heap allocations.
#[derive(Default)]
struct CascadeScratch {
    applying: Vec<u32>,
    normal: Vec<u32>,
    important: Vec<u32>,
    customs: Vec<&'static CustomDecl>,
    custom_groups: Vec<css_vars::Group>,
    decls: Vec<Decl>,
    groups: Vec<css_vars::Group>,
    wide: Vec<(css_schema::StyleProp, css_schema::CssWide)>,
}

impl CascadeScratch {
    fn clear(&mut self) {
        self.applying.clear();
        self.normal.clear();
        self.important.clear();
        self.customs.clear();
        self.custom_groups.clear();
        self.decls.clear();
        self.groups.clear();
        self.wide.clear();
    }
}

/// Reuses an empty `Vec<&T>`'s allocation for a different lifetime `'b`.
fn reuse_refs<'b, T>(mut v: Vec<&T>) -> Vec<&'b T> {
    v.clear();
    v.into_iter().map(|_| unreachable!()).collect()
}

/// Key for pre-match style sharing: valid only when the node has a parent element (not `:root`),
/// no own attributes/flags/inline-vars/motion/runs, no container conditions on its simple rules,
/// and all complex rule candidates of its `kind_id` are excluded by `parent.bloom`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct PreShareKey {
    parent_id: u64,
    parent_bloom_id: u32,
    kind_id: u32,
    states: u16,
    measured: bool,
}

/// Computes one node's style; whether what its children inherit changed.
///
/// # Safety
///
/// As [`restyle`].
unsafe fn style_one(e: &mut Engine, n: *mut Node, parent: &Inherited) -> bool {
    crate::trace::count!(crate::trace::Counter::Restyled);
    crate::trace::per_node!(crate::trace::PerNode::Restyle, n);
    // SAFETY: the caller's contract.
    crate::trace::kind_of!(k = unsafe { node::at(n) });
    crate::trace::lap!(start t = crate::trace::Phase::Match, k);
    // SAFETY: the caller's contract.
    let node = unsafe { node::at(n) };
    if node.css.anonymous() {
        // SAFETY: as above.
        return unsafe { style_anonymous(n, parent) };
    }
    if e.sheet.is_none() {
        return false;
    }

    // Compute `pre_key` ONCE before matching; only nodes with a parent element (never `:root`),
    // no attributes/flags/dir_hint/inline_vars/motion/run, no complex candidates passing
    // `parent.bloom`, and no container conditions on their simple rules may use `e.pre_share`.
    let has_parent_element = {
        let mut p = node.parent;
        // SAFETY: the caller's contract.
        if !p.is_null() && unsafe { node::at(p) }.css.anonymous() {
            // SAFETY: as above.
            p = unsafe { node::at(p) }.parent;
        }
        !p.is_null() || e.doc_root.is_some_and(|d| d != n as usize)
    };
    let pre_key: Option<PreShareKey> = if has_parent_element
        && node.css.attrs().is_empty()
        && node.css.flags == 0
        && node.css.dir_hint().is_none()
        && !node.css.has_inline_vars()
        && !node.css.has_motion()
        && !node.css.run()
    {
        let kind_id = node.css.kind_id;
        let component = node.css.element.unwrap_or(NO_ELEMENT);
        let sheet = e.sheet.as_ref().expect("checked above");
        let excluded = if sheet.complex().is_empty() {
            true
        } else if let Some(&cached) = e.complex_excluded.get(&(parent.bloom_id, kind_id)) {
            cached
        } else {
            let classes = e.classes.get(&node.css.class_list);
            let candidates =
                sheet.kind_complex_candidates(&mut e.cache, kind_id, component, classes);
            let ex = candidates
                .iter()
                .all(|&(_, need)| (0..4).any(|k| need[k] & !parent.bloom[k] != 0));
            e.complex_excluded.insert((parent.bloom_id, kind_id), ex);
            ex
        };
        if excluded {
            let classes = e.classes.get(&node.css.class_list);
            let summary = sheet.kind_simple_summary(&mut e.cache, kind_id, component, classes);
            if !summary.has_container {
                let css_box = node.follows_css();
                let unreached = summary.is_empty
                    && !css_box
                    && parent.paint.direction() == css_schema::Direction::Ltr;
                if unreached || (!node.layout_prop() && node.css.inline_paint().is_empty()) {
                    let eff_states = node_state_bits(&node.css) & summary.states;
                    Some(PreShareKey {
                        parent_id: parent.id,
                        parent_bloom_id: parent.bloom_id,
                        kind_id,
                        states: eff_states,
                        measured: node.has_measure(),
                    })
                } else {
                    None
                }
            } else {
                None
            }
        } else {
            None
        }
    } else {
        None
    };

    if let Some(pk) = pre_key
        && let Some((id, rules_len, shared)) = e.pre_share.get(&pk)
    {
        let (id, _rules_len, shared) = (*id, *rules_len, Rc::clone(shared));
        crate::trace::count!(crate::trace::Counter::RulesMatched, _rules_len as usize);
        crate::trace::lap!(t => crate::trace::Phase::Share);
        crate::trace::count!(crate::trace::Counter::Shared);
        node.css.set_reads_style_queries(false);
        node.css.set_inherits_layout(false);
        // SAFETY: as above.
        let inherited = unsafe { take_style(e, n, &shared, Vec::new(), id) };
        // SAFETY: as above.
        unsafe { take_container(e, n, &shared, false) };
        return inherited;
    }

    let Some(sheet) = e.sheet.as_ref() else {
        return false;
    };
    let tree = Tree::for_node(
        &e.siblings,
        e.classes.slots(),
        &e.kind_blooms,
        e.doc_root,
        e.dir_nodes > 0,
        n,
        parent.bloom,
    );
    // `rem`: the document root's font size, except in the document root's own values (its
    // `font-size: 2rem` is twice the initial one).
    let rf = if e.doc_root == Some(n as usize) { e.rf() } else { e.rem() };
    let env = &e.media;
    // `@container` conditions against the node's containers' boxes of the last layout and
    // their custom properties of this pass.
    let mut reads_style = false;
    let (whole_id, reads_conditions) = if sheet.stylesheet().containers.is_empty() {
        (
            sheet.match_node_into(
                &mut e.cache,
                &tree,
                n,
                &e.bits,
                &mut e.cascade_scratch.applying,
            ),
            false,
        )
    } else {
        let (styled, sized) = (&e.style_conditions, !e.containers.is_empty());
        sheet.match_node_in_into(
            &mut e.cache,
            &tree,
            n,
            &e.bits,
            |c| {
                reads_style |= styled.get(usize::from(c)) == Some(&true);
                // SAFETY: the caller's contract; the ancestors were styled before the node.
                unsafe { container_condition_holds(sheet, c, n, env, sized) }
            },
            &mut e.cascade_scratch.applying,
        )
    };
    let rules_len = e.cascade_scratch.applying.len() as u32;
    let applying_empty = rules_len == 0;
    crate::trace::count!(
        crate::trace::Counter::RulesMatched,
        rules_len as usize
    );
    crate::trace::lap!(t => crate::trace::Phase::Share);
    // SAFETY: the caller's contract.
    unsafe { node::at(n) }.css.set_reads_style_queries(reads_style);
    // SAFETY: the caller's contract.
    let node = unsafe { node::at(n) };
    // One of nucss's components is a CSS box, with a class or without (its `layout` prop is its inline
    // style); a node of NitroUI's own follows NitroUI's semantics until CSS reaches it (`Node::follows_css`).
    let css_box = node.follows_css();
    // A node with nothing of its own (no `layout` prop, no inline paint) gets the style of an
    // earlier node of this pass with the same rules, element and context, as browsers share
    // styles: a list of a thousand alike cards is styled once. So does a node CSS doesn't reach
    // (no rule, no class), whatever its props: its cascade is its parent's context alone (its
    // `layout` prop stays its style; its inline paint is left out in `take_style`).
    let dir_hint = node.css.dir_hint();
    let parent_dir = parent.paint.direction();
    let unreached = applying_empty
        && !css_box
        && dir_hint.is_none()
        && parent_dir == css_schema::Direction::Ltr;
    // The declarations of the key frames that show now, which a style in flight can't hold
    // (`motion_layout`): such a node's cascade is its own.
    let overrides: Vec<Decl> = node
        .css
        .motion()
        .map_or_else(Vec::new, |m| m.overrides.clone());
    // Its text metrics in flight (`motion_metrics`), which its cascade takes the same way.
    let metrics: Vec<Decl> = node
        .css
        .motion()
        .map_or_else(Vec::new, |m| m.metrics.clone());
    let had_metrics = node
        .css
        .motion()
        .is_some_and(|m| m.metric_last.is_some());
    // A run's inline style (its component's `color`, `fontSize`, `fontWeight` props).
    let run_inline: Vec<Decl> = if node.css.run() {
        e.runs.inline_of(n)
    } else {
        Vec::new()
    };
    let has_inline_vars = node.css.has_inline_vars();
    let has_extra_decls = !overrides.is_empty() || !metrics.is_empty() || !run_inline.is_empty();
    let own = !node.css.inline_paint().is_empty()
        || node.layout_prop()
        || has_extra_decls
        || has_inline_vars;
    let key = (!has_inline_vars && (unreached || !own)).then(|| ShareKey {
        parent: parent.id,
        element: node.css.element,
        css_box,
        measured: node.has_measure(),
        dir_hint,
        rules: match whole_id {
            Some(id) => ShareRules::Whole(id),
            None => ShareRules::Part(std::mem::take(&mut e.cascade_scratch.applying)),
        },
    });
    if let Some(k) = &key
        && let Some((id, shared)) = e.share.get(k)
    {
        let (id, shared) = (*id, Rc::clone(shared));
        if let Some(pk) = pre_key
            && !reads_conditions
            && !reads_style
        {
            e.pre_share.insert(pk, (id, rules_len, Rc::clone(&shared)));
        }
        if let Some(ShareKey {
            rules: ShareRules::Part(v),
            ..
        }) = key
        {
            e.cascade_scratch.applying = v;
        }
        crate::trace::count!(crate::trace::Counter::Shared);
        // A shared style never reads the parent's own values (see below).
        node.css.set_inherits_layout(false);
        // SAFETY: as above.
        let inherited = unsafe { take_style(e, n, &shared, Vec::new(), id) };
        // SAFETY: as above.
        unsafe { take_container(e, n, &shared, reads_conditions) };
        return inherited;
    }
    crate::trace::lap!(t => crate::trace::Phase::Cascade);
    let mut scratch = std::mem::take(&mut e.cascade_scratch);
    let applying: &[u32] = match &key {
        Some(ShareKey {
            rules: ShareRules::Part(v),
            ..
        }) => v.as_slice(),
        _ => scratch.applying.as_slice(),
    };
    let rules = &sheet.stylesheet().rules;
    // Normal declarations in cascade order, then `!important` ones: an important declaration
    // beats every normal one, and among important ones an earlier layer wins, the unlayered
    // ones lose to every layer (CSS Cascade 5 §6.4).
    // A part's rule (`::placeholder`, `::selection`) styles that part, not the node; the
    // engine draws no parts yet, so it applies none (the compiler warns).
    let usable = |i: &u32| {
        let r = &rules[*i as usize];
        !r.starting
            && !r.exit
            && !r
                .selector
                .subject
                .pseudo
                .iter()
                .any(|p| matches!(p.known(), Some(css_schema::Pseudo::Part(_))))
    };
    scratch.normal.clear();
    scratch.important.clear();
    for &i in applying {
        if usable(&i) {
            if rules[i as usize].important {
                scratch.important.push(i);
            } else {
                scratch.normal.push(i);
            }
        }
    }
    scratch.important.sort_by_key(|i| {
        let (layer, specificity, source) = sheet.cascade_key(*i);
        (Reverse(layer), specificity, source)
    });
    // Where each declaration comes from, for `revert` and `revert-layer`: the user agent's, or
    // an author's layer in layer order. Kept only when the stylesheet has one of them.
    let rolls_back = e.reads.rolls_back;
    let group = |i: u32| -> css_vars::Group { 2 + u64::from(sheet.cascade_key(i).0) };
    // Custom properties cascade as every property: the normal ones, inline ones, then the important ones.
    let inline_customs: &[CustomDecl] = if has_inline_vars {
        e.inline_vars.get(&(n as usize)).map_or(&[], Vec::as_slice)
    } else {
        &[]
    };
    let inline_rolls_back = inline_customs.iter().any(|c| {
        matches!(
            c.value.as_slice(),
            [css_schema::Component::Ident(k)]
                if k.eq_ignore_ascii_case("revert") || k.eq_ignore_ascii_case("revert-layer")
        )
    });
    let mut customs: Vec<&CustomDecl> = reuse_refs(std::mem::take(&mut scratch.customs));
    scratch.custom_groups.clear();
    let customs_rolled: Vec<&CustomDecl>;
    let customs_slice: &[&CustomDecl] = if rolls_back || inline_rolls_back {
        for &i in &scratch.normal {
            let g = group(i);
            for c in &rules[i as usize].custom {
                customs.push(c);
                scratch.custom_groups.push(g);
            }
        }
        for c in inline_customs {
            customs.push(c);
            scratch.custom_groups.push(css_vars::Group::MAX);
        }
        for &i in &scratch.important {
            let g = group(i);
            for c in &rules[i as usize].custom {
                customs.push(c);
                scratch.custom_groups.push(g);
            }
        }
        if customs.is_empty() {
            &[]
        } else {
            customs_rolled = css_vars::rollback_custom(&customs, &scratch.custom_groups);
            &customs_rolled
        }
    } else {
        for &i in &scratch.normal {
            customs.extend(rules[i as usize].custom.iter());
        }
        customs.extend(inline_customs.iter());
        for &i in &scratch.important {
            customs.extend(rules[i as usize].custom.iter());
        }
        &customs
    };
    crate::trace::lap!(t => crate::trace::Phase::Cascade);
    // SAFETY: the caller's contract.
    let reached = !applying.is_empty() || unsafe { node::at(n) }.follows_css();
    // The element's own defaults first (a browser's UA stylesheet), for a node CSS reaches: a
    // node nothing of CSS reaches stays exactly as NitroUI makes it.
    // SAFETY: as above.
    let ua = if reached {
        ua_declarations(unsafe { node::at(n) }.css.element)
    } else {
        &[]
    };
    scratch.decls.clear();
    scratch.decls.extend_from_slice(ua);
    scratch.groups.clear();
    if rolls_back {
        scratch.groups.resize(ua.len(), css_vars::USER_AGENT);
    }
    if let Some(d) = dir_hint {
        scratch.decls.push(Decl::Direction(d));
        if rolls_back {
            scratch.groups.push(css_vars::PRESENTATIONAL);
        }
    }
    let rule_decls = |list: &[u32], decls: &mut Vec<Decl>, groups: &mut Vec<css_vars::Group>| {
        for i in list {
            let known = rules[*i as usize].decls.iter().filter_map(|d| d.known());
            if rolls_back {
                let g = group(*i);
                for d in known {
                    decls.push(d.clone());
                    groups.push(g);
                }
            } else {
                decls.extend(known.cloned());
            }
        }
    };
    // What motion puts into the cascade: above every normal declaration, below the important
    // ones, where CSS puts animations (CSS Cascade 5 §6.1).
    let motion_decls =
        |list: Vec<Decl>, decls: &mut Vec<Decl>, groups: &mut Vec<css_vars::Group>| {
            if rolls_back {
                groups.extend(std::iter::repeat_n(css_vars::Group::MAX, list.len()));
            }
            decls.extend(list);
        };
    rule_decls(&scratch.normal, &mut scratch.decls, &mut scratch.groups);
    // A run's inline style beats every normal declaration and loses to the important ones (CSS Cascade 5 §6.1).
    if !run_inline.is_empty() {
        motion_decls(run_inline, &mut scratch.decls, &mut scratch.groups);
    }
    motion_decls(overrides, &mut scratch.decls, &mut scratch.groups);
    // The same cascade without the text metrics in flight: what the node's CSS says they are,
    // which their transitions are decided on.
    let without_metrics = (!metrics.is_empty()).then(|| {
        let (mut d, mut g) = (scratch.decls.clone(), scratch.groups.clone());
        rule_decls(&scratch.important, &mut d, &mut g);
        (d, g)
    });
    motion_decls(metrics, &mut scratch.decls, &mut scratch.groups);
    rule_decls(&scratch.important, &mut scratch.decls, &mut scratch.groups);
    let registered = &sheet.stylesheet().properties;
    let prefers = e.media.dark;
    let parent_dark = if e.reads.color_scheme {
        css_paint::used_dark(&[], &parent.paint, prefers)
    } else {
        prefers
    };
    // Phase 1 of the cascade: compute `direction` before resolving flow-relative logical
    // properties so logical and physical declarations compete by normal cascade order
    // (CSS Logical Properties 1 §1.1).
    let computed_dir = if !e.reads.direction && dir_hint.is_none() {
        parent_dir
    } else {
        let mut dir_decls: Vec<Decl> = Vec::new();
        let mut dir_groups: Vec<css_vars::Group> = Vec::new();
        for (idx, d) in scratch.decls.iter().enumerate() {
            if d.prop() == css_schema::StyleProp::Direction {
                dir_decls.push(d.clone());
                if rolls_back {
                    dir_groups.push(scratch.groups[idx]);
                }
            }
        }
        let dir_rolled = if rolls_back {
            css_vars::rollback(&dir_decls, &dir_groups)
        } else {
            std::borrow::Cow::Borrowed(dir_decls.as_slice())
        };
        match dir_rolled.last() {
            None => parent_dir,
            Some(Decl::Direction(d)) if d.is_known() => *d,
            Some(Decl::Wide(_, css_schema::CssWide::Initial)) => css_schema::Direction::Ltr,
            Some(d @ Decl::Pending { .. }) => {
                let tmp_vars =
                    css_vars::compute(Some(&parent.vars), customs_slice, registered, parent_dark);
                let own = css_vars::resolve(std::slice::from_ref(d), &tmp_vars, parent_dark);
                match own.decls.last() {
                    Some(Decl::Direction(d)) if d.is_known() => *d,
                    Some(Decl::Wide(_, css_schema::CssWide::Initial)) => {
                        css_schema::Direction::Ltr
                    }
                    _ => parent_dir,
                }
            }
            _ => parent_dir,
        }
    };
    let rtl = computed_dir == css_schema::Direction::Rtl;
    // Phase 2: canonicalize flow-relative inline longhands to their physical `Left`/`Right`
    // counterparts in-place before rollback and `var()` resolution.
    if e.reads.logical {
        for d in &mut scratch.decls {
            if d.has_logical() {
                let prev = std::mem::replace(d, Decl::Order(0));
                *d = prev.resolve_logical(rtl);
            }
        }
    }
    let rolled = if rolls_back {
        css_vars::rollback(&scratch.decls, &scratch.groups)
    } else {
        std::borrow::Cow::Borrowed(scratch.decls.as_slice())
    };
    crate::trace::lap!(t => crate::trace::Phase::Vars);
    // The node's used color scheme, which `light-dark()` picks by (CSS Color 5) in its custom
    // properties and its values: its own `color-scheme`, else its parent's, under the
    // preference. A `color-scheme` read from a custom property is substituted first with the
    // parent's scheme (`color-scheme` is computed before the colors that depend on it).
    // No rule declares `color-scheme`: every node is in the preference (the root's `light dark`).
    let declared_scheme = if e.reads.color_scheme {
        rolled
            .iter()
            .rev()
            .find(|d| d.prop() == css_schema::StyleProp::ColorScheme)
    } else {
        None
    };
    let dark = match declared_scheme {
        Some(d @ Decl::Pending { .. }) => {
            let vars = css_vars::compute(Some(&parent.vars), customs_slice, registered, parent_dark);
            let own = css_vars::resolve(std::slice::from_ref(d), &vars, parent_dark);
            css_paint::used_dark(&own.decls, &parent.paint, prefers)
        }
        Some(_) => css_paint::used_dark(&rolled, &parent.paint, prefers),
        None => parent_dark,
    };
    let vars = css_vars::compute(Some(&parent.vars), customs_slice, registered, dark);
    let resolved = css_vars::resolve_with_dir(&rolled, &vars, dark, rtl);
    crate::trace::lap!(t => crate::trace::Phase::Values);
    // `css-vars` leaves two CSS-wide keywords to the caller: `inherit` on a property that
    // doesn't inherit (the parent's computed value, below) and `initial` on one that does (its
    // initial value; of the layout, `font-size`).
    scratch.wide.clear();
    for d in resolved.decls.iter() {
        if let Decl::Wide(p, k) = d {
            scratch.wide.push((*p, *k));
        }
    }
    // `cq*` units: the boxes of the node's nearest containers (CSS Contain 3 §6); with no
    // container anywhere, the small viewport (no walk up the ancestors).
    let cq = if e.containers.is_empty() {
        (None, None)
    } else {
        // SAFETY: the caller's contract; the ancestors were styled before the node.
        unsafe { container_units(n) }
    };
    let _ = css_values::take_container_read();
    let mut parent_lens = Lens::new(rf, &e.units).with_em(parent.em);
    parent_lens.viewport.container = cq;
    let initial_font = scratch.wide.iter().any(|(p, k)| {
        *p == css_schema::StyleProp::FontSize && *k == css_schema::CssWide::Initial
    });
    let em = if initial_font {
        rf
    } else {
        css_values::font_size(&resolved.decls, &parent_lens, &|_| None).unwrap_or(parent.em)
    };
    let mut lens = Lens::new(rf, &e.units).with_em(em);
    lens.viewport.container = cq;
    // Registered custom properties with a syntax compute on the declaring element (CSS Properties
    // and Values API 1 §2.4): once `lens` (the node's own `em` and container units) is known,
    // canonicalize registered declarations only when the sheet has typed `@property` rules and
    // this node declares one.
    // Shortcut: `font-size` is not recomputed in this second pass, so an `em` in `font-size`
    // reading a registered property stays relative to the parent's font size.
    let mut vars = vars;
    let mut resolved = resolved;
    if !customs_slice.is_empty()
        && !registered.is_empty()
        && customs_slice.iter().any(|c| {
            registered
                .iter()
                .any(|r| !r.syntax.is_empty() && r.name == c.name)
        })
    {
        let computed_vars = css_vars::compute_with(
            Some(&parent.vars),
            customs_slice,
            registered,
            dark,
            Some(&|l| css_values::len(l, &lens)),
        );
        if computed_vars != vars {
            // Keep pass-1 `font-size` declarations in `resolved.decls` so painted text size and
            // `motion_metrics` match `em` / `lens` / children when `font-size` itself referenced a
            // registered property with `em`.
            let pass1_font: Vec<Decl> = resolved
                .decls
                .iter()
                .filter(|d| d.prop() == css_schema::StyleProp::FontSize)
                .cloned()
                .collect();
            vars = computed_vars;
            resolved = css_vars::resolve_with_dir(&rolled, &vars, dark, rtl);
            if !pass1_font.is_empty()
                || resolved
                    .decls
                    .iter()
                    .any(|d| d.prop() == css_schema::StyleProp::FontSize)
            {
                let decls = resolved.decls.to_mut();
                decls.retain(|d| d.prop() != css_schema::StyleProp::FontSize);
                decls.extend(pass1_font);
            }
            scratch.wide.clear();
            for d in resolved.decls.iter() {
                if let Decl::Wide(p, k) = d {
                    scratch.wide.push((*p, *k));
                }
            }
        }
    }
    scratch.customs = reuse_refs(customs);
    // `inherit` takes the parent's own computed value: such a style is the node's own.
    let inherits_from_parent = scratch
        .wide
        .iter()
        .any(|(_, k)| *k == css_schema::CssWide::Inherit);

    // The layout fields an `!important` declaration sets.
    let important_fields = scratch
        .important
        .iter()
        .flat_map(|i| rules[*i as usize].decls.iter().filter_map(|d| d.known()))
        .filter_map(|d| crate::style::important_bit(d.prop().to_physical(rtl)))
        .fold(0u64, |m, b| m | (1u64 << b));
    // SAFETY: the caller's contract.
    let node = unsafe { node::at(n) };
    let (computed, facts) = if applying.is_empty() && !css_box && !rtl {
        // Nothing of CSS or RTL reaches the node: its `layout` prop style stays as it is.
        let facts = css_values::facts(&resolved.decls);
        #[cfg(debug_assertions)]
        {
            let non_wide: Vec<Decl> = resolved
                .decls
                .iter()
                .filter(|d| !matches!(d, Decl::Wide(..)))
                .cloned()
                .collect();
            debug_assert_eq!(facts, css_values::facts(&non_wide));
        }
        (None, facts)
    } else {
        let base = if css_box {
            css_layout::css_box_base(rtl)
        } else {
            let mut b = nitro_default();
            if rtl {
                b.direction = taffy::Direction::Rtl;
            }
            b
        };
        let (mut style, facts) =
            css_values::layout_facts(base, &resolved.decls, &lens, &mut e.calcs).into_parts();
        #[cfg(debug_assertions)]
        if !scratch.wide.is_empty() {
            let non_wide: Vec<Decl> = resolved
                .decls
                .iter()
                .filter(|d| !matches!(d, Decl::Wide(..)))
                .cloned()
                .collect();
            debug_assert_eq!(facts, css_values::facts(&non_wide));
        }
        // The parent element: a scroll view's anonymous content is not one.
        let parent_element = node.layout_parent();
        let has_inherit = !parent_element.is_null()
            && scratch
                .wide
                .iter()
                .any(|(_, k)| *k == css_schema::CssWide::Inherit);
        // The `display` of our components' `layout` prop, an inline style as the other fields
        // (a hidden view's `display: none` below beats it).
        let inline_mask = node.css.inline_mask();
        let inline_disp = crate::style::inline_display(inline_mask)
            .filter(|_| important_fields & (1u64 << crate::style::field::DISPLAY) == 0);
        let has_props = node.style.is_some() || inline_mask.is_some();
        if has_inherit || inline_disp.is_some() || has_props {
            let mut mutable = style.to_style();
            if has_inherit {
                // SAFETY: as above; the parent was styled before its children.
                let from = unsafe { node::at(parent_element) }.styled().to_style();
                for (p, k) in &scratch.wide {
                    if *k == css_schema::CssWide::Inherit {
                        inherit(&mut mutable, &from, *p, &mut e.calcs);
                    }
                }
            }
            if let Some(d) = inline_disp {
                mutable.display = d;
            }
            if has_props {
                // An `!important` declaration beats the `layout` prop, a normal inline style (CSS
                // Cascade 5 §6.1: importance before element-attached styles).
                let props_style = node.prop_style().to_style();
                merge_props(&mut mutable, &props_style, inline_mask, important_fields);
            }
            style = taffy::LayoutStyle::from_style(mutable);
        }
        (Some(style), facts)
    };
    // A scroll view: the axes its `overflow` closes to the user, from the values as declared (the layout style has
    // `visible` beside a scrolling axis as `hidden`, which the user can scroll and `hidden` not).
    let locks = if node.css.element == Some(css_schema::catalog::component::SCROLL) {
        let mut declared = facts.declared_overflow;
        if let Some(style) = &computed {
            // `inherit`: the parent's computed value, as the layout has it.
            let overflow = style.overflow();
            for (p, k) in &scratch.wide {
                if *k == css_schema::CssWide::Inherit {
                    match p {
                        css_schema::StyleProp::OverflowX => declared.x = overflow.x,
                        css_schema::StyleProp::OverflowY => declared.y = overflow.y,
                        _ => {}
                    }
                }
            }
        }
        // The `layout` prop, the inline style.
        let (x, y) = crate::style::inline_overflow(
            node.prop_style(),
            node.css.inline_mask(),
            important_fields,
        );
        declared.x = x.unwrap_or(declared.x);
        declared.y = y.unwrap_or(declared.y);
        css_values::scroll_locks(declared)
    } else {
        (false, false)
    };
    let calcs = e.calcs.take_pending();
    crate::trace::lap!(t => crate::trace::Phase::PaintStyle);
    // Paint: the visual properties CSS declares or the node inherits.
    let kind = paint_kind(node);
    let paint_env = css_paint::PaintEnv { lens };
    let box_transparent = kind == css_paint::NodeKind::Box
        && parent.paint.is_box_transparent(em)
        && !resolved.decls.iter().any(css_paint::decl_affects_paint);
    let (list_rc, paint_inherited, part): (
        Rc<PaintList>,
        Rc<css_paint::Inherited>,
        Option<css_paint::StyleValue>,
    ) = if box_transparent {
        #[cfg(debug_assertions)]
        {
            let (full_list, full_inh) =
                css_paint::compute(kind, &resolved.decls, &parent.paint, &paint_env);
            debug_assert!(full_list.is_empty());
            debug_assert_eq!(full_inh, *parent.paint);
        }
        (Rc::clone(&e.empty_paint), Rc::clone(&parent.paint), None)
    } else {
        let (mut list, paint_inh) =
            css_paint::compute(kind, &resolved.decls, &parent.paint, &paint_env);
        // A text field's `::placeholder`: its own records, after the field's.
        let part = (kind == css_paint::NodeKind::TextField)
            .then(|| placeholder(sheet, applying, &vars, dark, &paint_inh, &paint_env))
            .flatten();
        if let Some(v) = &part {
            list.push((css_schema::StyleProp::Placeholder, v.clone()));
            list.sort_by_key(|(p, _)| p.code());
        }
        let list_rc = if list.is_empty() {
            Rc::clone(&e.empty_paint)
        } else {
            Rc::new(list)
        };
        (list_rc, Rc::new(paint_inh), part)
    };
    // A run has no box: nothing of its paint waits for one.
    let needs = if kind == css_paint::NodeKind::Run {
        // What its rules declare that a run doesn't take, for a debug build's report.
        let dropped: Vec<css_schema::StyleProp> = scratch
            .normal
            .iter()
            .chain(scratch.important.iter())
            .flat_map(|i| rules[*i as usize].decls.iter().filter_map(|d| d.known()))
            .map(Decl::prop)
            .filter(|p| !css_paint::RUN.contains(p) && p.kind() != css_schema::StyleKind::Unknown)
            .collect();
        e.runs.set_dropped(n, dropped);
        css_paint::BoxNeeds::Nothing
    } else if box_transparent
        || (whole_id.is_some_and(|id| !e.cache.may_need_box(id))
            && !has_extra_decls
            && !inherits_from_parent
            && ua.is_empty())
    {
        debug_assert_eq!(
            css_paint::BoxNeeds::Nothing,
            css_paint::box_needs(&resolved.decls)
        );
        css_paint::BoxNeeds::Nothing
    } else {
        css_paint::box_needs(&resolved.decls)
    };
    let paint_input = (needs != css_paint::BoxNeeds::Nothing).then(|| {
        let radii = (needs == css_paint::BoxNeeds::Radii)
            .then(|| css_paint::radii_spec(&resolved.decls, &parent.paint, &paint_env));
        Rc::new(PaintInput {
            kind,
            decls: resolved.decls.to_vec(),
            parent: (*parent.paint).clone(),
            lens,
            // Only the radii follow the box: after layout they go into this list.
            before: (needs == css_paint::BoxNeeds::Radii).then(|| (*list_rc).clone()),
            part: part.clone(),
            radii,
            cache: RefCell::new(PaintBoxCache::default()),
        })
    });
    crate::trace::lap!(t => crate::trace::Phase::Values);
    let mut order = facts.order;
    if scratch
        .wide
        .iter()
        .any(|w| *w == (css_schema::StyleProp::Order, css_schema::CssWide::Inherit))
    {
        // SAFETY: as above.
        let p = unsafe { node::at(n) }.layout_parent();
        // SAFETY: as above; the parent was styled before its children.
        order = if p.is_null() {
            0
        } else {
            unsafe { node::at(p) }.css.order()
        };
    }
    let mut z_index = facts.z_index;
    if scratch
        .wide
        .contains(&(css_schema::StyleProp::ZIndex, css_schema::CssWide::Inherit))
    {
        // SAFETY: as above.
        let p = unsafe { node::at(n) }.parent;
        // SAFETY: as above; the parent was styled before its children.
        z_index = if p.is_null() {
            None
        } else {
            crate::stacking::z_of(e, p)
        };
    }
    // SAFETY: as above.
    unsafe { node::at(n) }.css.set_inherits_layout(inherits_from_parent);
    crate::trace::lap!(t => crate::trace::Phase::Motion);
    // Its transitions and animations, when the stylesheet declares any at all.
    let motion = if e.motion.sheet {
        css_motion::Declared::of(&resolved.decls).map(Rc::new)
    } else {
        None
    };
    // The `@keyframes` of its animations, computed as its own values are.
    let keyframes = match &motion {
        Some(m) if !m.animations.is_empty() && e.motion.active() => {
            // What its layout style starts from, as above: a key frame's layout values are
            // computed as its own are.
            let frame_base = computed.as_ref().map(|_| {
                if css_box {
                    css_layout::css_box_base(rtl)
                } else {
                    let mut base = nitro_default();
                    if rtl {
                        base.direction = taffy::Direction::Rtl;
                    }
                    base
                }
            });
            Some(Rc::new(crate::motion::Keyframes::resolve(
                sheet.stylesheet(),
                &e.bits,
                m,
                &resolved.decls,
                &vars,
                dark,
                kind,
                &parent.paint,
                lens,
                parent.em,
                frame_base.as_ref(),
                &mut e.calcs,
                paint_inherited.interpolates_keywords(),
                rtl,
            )))
        }
        _ => None,
    };
    // Its text metrics as its CSS says them, for a node whose declarations can put one in
    // motion (or that had one): from this cascade, or — with one in flight in it — from the
    // same cascade without those.
    let metric_target = if e.motion.active()
        && (had_metrics || crate::motion_metrics::concerns(motion.as_deref(), keyframes.as_deref()))
    {
        Some(Rc::new(match &without_metrics {
            None => crate::motion_metrics::of(&paint_inherited),
            Some((d, g)) => {
                let d_canon: Vec<Decl>;
                let d_slice: &[Decl] = if e.reads.logical {
                    d_canon = d.iter().cloned().map(|x| x.resolve_logical(rtl)).collect();
                    &d_canon
                } else {
                    d.as_slice()
                };
                let d = if rolls_back {
                    css_vars::rollback(d_slice, g)
                } else {
                    std::borrow::Cow::Borrowed(d_slice)
                };
                let plain = css_vars::resolve_with_dir(&d, &vars, dark, rtl);
                let em = css_values::font_size(&plain.decls, &parent_lens, &|_| None)
                    .unwrap_or(parent.em);
                let mut lens = Lens::new(rf, &e.units).with_em(em);
                lens.viewport.container = cq;
                let env = css_paint::PaintEnv { lens };
                crate::motion_metrics::of(
                    &css_paint::compute(kind, &plain.decls, &parent.paint, &env).1,
                )
            }
        }))
    } else {
        None
    };
    // `@starting-style` (CSS Transitions 2 §3.3): the rules inside it join the cascade for the
    // style a node transitions from when it starts being rendered. Computed only for a node
    // such a rule matches and that has transitions.
    let starts = |i: &u32| {
        let r = &rules[*i as usize];
        r.starting
            && !r
                .selector
                .subject
                .pseudo
                .iter()
                .any(|p| matches!(p.known(), Some(css_schema::Pseudo::Part(_))))
    };
    let starting = if e.motion.active()
        && motion.as_ref().is_some_and(|m| !m.transitions.is_empty())
        && applying.iter().any(starts)
    {
        let normal = applying
            .iter()
            .filter(|i| (usable(i) || starts(i)) && !rules[**i as usize].important);
        let mut important: Vec<&u32> = applying
            .iter()
            .filter(|i| (usable(i) || starts(i)) && rules[**i as usize].important)
            .collect();
        important.sort_by_key(|i| {
            let (layer, specificity, source) = sheet.cascade_key(**i);
            (Reverse(layer), specificity, source)
        });
        let decls: Vec<Decl> = ua
            .iter()
            .cloned()
            .chain(dir_hint.map(Decl::Direction))
            .chain(
                normal
                    .chain(important)
                    .flat_map(|i| rules[*i as usize].decls.iter().filter_map(|d| d.known()))
                    .cloned(),
            )
            .map(|d| if e.reads.logical { d.resolve_logical(rtl) } else { d })
            .collect();
        let decls = css_vars::resolve_with_dir(&decls, &vars, dark, rtl)
            .decls
            .into_owned();
        let (list, _) = css_paint::compute(kind, &decls, &parent.paint, &paint_env);
        // The layout properties the starting rules declare, each as the node's layout style
        // would have it with them: what its layout transitions start from. A layout style is
        // made for it only then, and only to read them out of (its `calc()`s go at once).
        let mut layout_props: Vec<css_schema::StyleProp> = Vec::new();
        if computed.is_some() {
            for d in applying
                .iter()
                .filter(|i| starts(i))
                .flat_map(|i| rules[*i as usize].decls.iter().filter_map(|d| d.known()))
            {
                let p = d.prop().to_physical(rtl);
                if css_motion::interp::is_layout(p) && !layout_props.contains(&p) {
                    layout_props.push(p);
                }
            }
        }
        let layout: PaintList = if layout_props.is_empty() {
            Vec::new()
        } else {
            let base = if css_box {
                css_layout::css_box_base(rtl)
            } else {
                let mut b = nitro_default();
                if rtl {
                    b.direction = taffy::Direction::Rtl;
                }
                b
            };
            let style = css_values::layout_style(base, &decls, &lens, &mut e.calcs);
            let values = layout_props
                .iter()
                .map(|p| (*p, crate::motion_layout::get(&style, *p, &e.calcs, paint_inherited.interpolates_keywords())))
                .filter(|(_, v)| *v != css_paint::StyleValue::Null)
                .collect();
            let made = e.calcs.take_pending();
            if !made.is_empty() {
                e.calcs.release(made);
            }
            values
        };
        Some(Rc::new(Starting {
            list,
            layout,
            input: PaintInput {
                kind,
                decls,
                parent: (*parent.paint).clone(),
                lens,
                before: None,
                part: None,
                radii: None,
                cache: RefCell::new(PaintBoxCache::default()),
            },
        }))
    } else {
        None
    };
    crate::trace::lap!(t => crate::trace::Phase::Values);
    let reads_units = css_values::take_container_read();
    let (container, container_names) =
        container_of(&resolved.decls, &scratch.wide, unsafe { node::at(n) });
    let cascaded = Rc::new(Cascaded {
        computed: computed.map(Rc::new),
        vars,
        em,
        list: list_rc,
        encoded: std::cell::OnceCell::new(),
        paint_inherited,
        paint_input,
        order,
        z_index,
        contents: facts.contents,
        contains_oof: facts.contains_oof,
        locks,
        motion,
        keyframes,
        starting,
        important: important_fields,
        metrics: metric_target,
        container,
        container_names,
        reads_units,
    });
    let id = e.next_style_id;
    e.next_style_id += 1;
    // A `calc()` handle belongs to one node; `inherit` reads the parent's own style; `cq*` units
    // read the node's own containers, which nodes of one parent context needn't share.
    let can_share = calcs.is_empty() && !inherits_from_parent && !reads_units;
    if let Some(k) = key {
        if can_share {
            e.share.insert(k, (id, Rc::clone(&cascaded)));
        } else if let ShareRules::Part(v) = k.rules {
            scratch.applying = v;
        }
    }
    if can_share
        && !reads_conditions
        && !reads_style
        && let Some(pk) = pre_key
    {
        e.pre_share
            .insert(pk, (id, rules_len, Rc::clone(&cascaded)));
    }
    scratch.clear();
    e.cascade_scratch = scratch;
    // SAFETY: as above.
    let inherited = unsafe { take_style(e, n, &cascaded, calcs, id) };
    // SAFETY: as above.
    unsafe { take_container(e, n, &cascaded, reads_conditions) };
    inherited
}

/// What the cascade gives a node from its matched rules and its parent's context alone, which
/// nodes with the same of both share (`ShareKey`).
#[derive(Debug)]
struct Cascaded {
    /// Its layout style from CSS (`None`: nothing of CSS reaches it).
    computed: Option<Rc<taffy::LayoutStyle>>,
    vars: Vars,
    em: f32,
    /// Its visual properties, inline paint not yet left out.
    list: Rc<PaintList>,
    /// Wire-encoded `list`, computed lazily once across all nodes sharing this `Cascaded`.
    encoded: std::cell::OnceCell<Rc<[u8]>>,
    paint_inherited: Rc<css_paint::Inherited>,
    /// What computing its paint in its box needs, when its paint depends on the box.
    paint_input: Option<Rc<PaintInput>>,
    order: i32,
    /// Its computed `z-index` (`None`: `auto`).
    z_index: Option<i32>,
    /// Its computed `display` is `contents`.
    contents: bool,
    /// It contains its out-of-flow descendants, `fixed` ones too (`css_values::contains_out_of_flow`).
    contains_oof: bool,
    /// A scroll view: its `overflow` closes its x / y axis to the user (`css_values::scroll_locks`).
    locks: (bool, bool),
    /// Its `transition-*` and `animation-*` declarations, when they can run anything.
    motion: Option<Rc<css_motion::Declared>>,
    /// The `@keyframes` of its animations, when it has any and a host plays them.
    keyframes: Option<Rc<crate::motion::Keyframes>>,
    /// Its style with the `@starting-style` rules that match it applied, when some do and it
    /// has transitions: what it transitions from when it starts being rendered.
    starting: Option<Rc<Starting>>,
    /// The layout fields an `!important` declaration of it sets (`style::field` bits).
    important: u64,
    /// Its computed `font-size`, `line-height` and `letter-spacing` as its CSS says them, when
    /// its declarations can put one in motion (`motion_metrics`).
    metrics: Option<Rc<crate::motion_metrics::Metrics>>,
    /// Its computed `container-type` and `container-name`.
    container: css_schema::ContainerType,
    container_names: Vec<String>,
    /// Its values read `cq*` units.
    reads_units: bool,
}

impl Cascaded {
    fn encoded_bytes(&self) -> Rc<[u8]> {
        Rc::clone(
            self.encoded
                .get_or_init(|| Rc::from(css_paint::encode(&self.list))),
        )
    }
}

/// A node's visual styles with its `@starting-style` rules applied.
#[derive(Debug)]
pub(crate) struct Starting {
    /// Computed without the node's box.
    list: PaintList,
    /// The layout properties its starting rules declare, with the values that interpolate
    /// (`motion_layout`): what its layout transitions start from.
    layout: PaintList,
    /// What computing them in the box needs.
    input: PaintInput,
}

/// The rule list part of a [`ShareKey`]: a fixed-size [`css_match::NodeMatch`] id when every
/// rule in the cached match applied (`0` when no rule applied), or the filtered rule indices when
/// states or conditions dropped some rules.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum ShareRules {
    Whole(u32),
    Part(Vec<u32>),
}

/// What a shared style comes from: the parent's context (`Inherited::id`), the node's matched
/// rules (in cascade order, with its states and position already decided by matching), its
/// element, whether it is a CSS box (CSS initial or NitroUI's defaults) and whether it is
/// measured (a text's paint).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct ShareKey {
    parent: u64,
    element: Option<css_schema::ComponentId>,
    css_box: bool,
    measured: bool,
    dir_hint: Option<css_schema::Direction>,
    rules: ShareRules,
}

/// Gives a node a cascaded style: its layout style, its paint changes, its order, what it hands
/// its children. Whether what its children inherit changed.
///
/// # Safety
///
/// As [`restyle`].
unsafe fn take_style(
    e: &mut Engine,
    n: *mut Node,
    cascaded: &Cascaded,
    calcs: Vec<u32>,
    id: u64,
) -> bool {
    // SAFETY: the caller's contract.
    crate::trace::kind_of!(k = unsafe { node::at(n) });
    crate::trace::span!(crate::trace::Phase::TakeStyle, k);
    // SAFETY: the caller's contract.
    let node = unsafe { node::at(n) };
    // The `calc()`s of the style it had are released at the end: a layout transition reads
    // the values it starts from out of them (`motion_layout::changed`).
    let old_calcs = node.css.replace_calcs(calcs);
    // A `calc-size()` is measured for the node it lays out (`layout::measure_sizes`).
    if !node.css.calcs().is_empty() {
        e.calcs.claim(node.css.calcs(), n as usize);
    }
    // The list as it is, unless the node's inline paint takes some of it.
    let own;
    let none = PaintList::new();
    let shared_list: Option<&Rc<PaintList>>;
    let list: &[(_, _)] = if cascaded.contents && !node.has_measure() && !node.parent.is_null() {
        // `display: contents` draws no box (CSS Display 3 §2.5); its children inherit as before.
        shared_list = None;
        &none
    } else if node.css.inline_paint().is_empty() {
        shared_list = Some(&cascaded.list);
        &cascaded.list
    } else {
        let mut l = (*cascaded.list).clone();
        without_inline(&mut l, node.css.inline_paint());
        own = l;
        shared_list = None;
        &own
    };
    // A node styled for the first time has no before-change style: nothing transitions.
    let first = node.css.paint_inherited.is_none();
    // Motion: only for a node whose rules declare some, or that has some running, and only
    // when a host plays it. Every other node goes on as before.
    if e.motion.active()
        && !node.css.values_only()
        && (cascaded.motion.is_some() || node.css.has_motion())
    {
        crate::motion::set_declared(&mut node.css, cascaded.motion.as_ref());
    }
    let moves = node.css.has_motion() && e.motion.active();
    // The style it is laid out with: its own, or — leaving with a `display` transition — its
    // own with the display it had, for the transition's time.
    let is_none =
        |s: Option<&taffy::LayoutStyle>| s.is_some_and(|s| s.display() == taffy::Display::None);
    let was_hidden = is_none(node.css.computed.as_deref());
    let target = if moves {
        let current = node.css.computed.clone();
        crate::motion::display_held(
            &mut e.motion,
            &mut node.css,
            n,
            current.as_deref(),
            cascaded.computed.clone(),
        )
    } else {
        cascaded.computed.clone()
    };
    let hidden = is_none(target.as_deref());
    // A node that starts being rendered has no before-change style: nothing transitions, but
    // from its `@starting-style` values.
    let entering = first || (was_hidden && !hidden);
    if moves {
        crate::motion::set_hidden(&mut e.motion, &mut node.css, n, hidden);
    }
    let moves = node.css.has_motion() && e.motion.active();
    let paint_inherited_changed = match &node.css.paint_inherited {
        Some(p) => !Rc::ptr_eq(p, &cascaded.paint_inherited) && **p != *cascaded.paint_inherited,
        None => true,
    };
    if paint_inherited_changed {
        let off_before = crate::stacking::self_off(node);
        node.css.paint_inherited = Some(Rc::clone(&cascaded.paint_inherited));
        if node.css.has_runs() {
            // What its runs differ from changed.
            crate::runs::changed(e, n);
        }
        node.css.set(node::CssNode::NOWRAP, cascaded.paint_inherited.nowrap());
        crate::stacking::compute_off(node);
        // SAFETY: as above.
        unsafe { crate::stacking::off_changed(e, n, off_before) };
    }
    let whole = cascaded.paint_input.is_none();
    let share_direct = whole && !moves && shared_list.is_some() && node.css.paint.is_none();
    if share_direct {
        node.css.replace_paint_input(None);
        let rc = shared_list.unwrap();
        if !rc.is_empty() {
            if node.has_measure()
                && rc.iter().any(|(p, _)| css_paint::affects_text_size(*p))
            {
                // SAFETY: as above.
                unsafe { node::mark_dirty(n) };
            }
            queue_shared_fresh(e, n, cascaded);
        }
    } else {
        let changes = match &cascaded.paint_input {
            None => {
                node.css.replace_paint_input(None);
                if let Some(rc) = shared_list
                    && node.css.paint.as_ref().is_some_and(|p| Rc::ptr_eq(p, rc))
                {
                    PaintList::new()
                } else {
                    css_paint::diff(node.css.paint_slice(), list)
                }
            }
            Some(input) => {
                // The rest waits for the layout, which gives the box; what sizes a text goes now.
                let old = node.css.replace_paint_input(Some(Rc::clone(input)));
                // What the box paint came from before this style change (the earliest since the
                // last box paint), for a node with motion: only what the change changed transitions.
                if let Some(m) = node.css.motion_mut() {
                    if m.input_before.is_none() {
                        m.input_before = old;
                    }
                    m.first_box |= entering;
                    if entering {
                        m.enter = cascaded.starting.clone();
                    }
                }
                node.css.set_paint_box_due(true);
                // SAFETY: as above.
                unsafe { node::touch(n) };
                let old_slice = node.css.paint_slice();
                if old_slice.iter().any(|(p, _)| css_paint::affects_text_size(*p))
                    || list.iter().any(|(p, _)| css_paint::affects_text_size(*p))
                {
                    let text = |l: &[(css_schema::StyleProp, css_paint::StyleValue)]| -> PaintList {
                        l.iter()
                            .filter(|(p, _)| css_paint::affects_text_size(*p))
                            .cloned()
                            .collect()
                    };
                    css_paint::diff(&text(old_slice), &text(list))
                } else {
                    PaintList::new()
                }
            }
        };
        if moves && entering && whole && cascaded.starting.is_some() && !hidden {
            // Its transitions from its `@starting-style` values, with its paint.
            let start = cascaded.starting.as_ref().map_or(&[][..], |s| &s.list[..]);
            let extra = crate::motion::entered(
                &mut e.motion,
                &mut node.css,
                cascaded.motion.as_ref(),
                start,
                list,
            );
            let mut all = changes;
            for (p, v) in extra {
                if !all.iter().any(|(q, _)| *q == p) {
                    all.push((p, v));
                }
            }
            if node.has_measure() && all.iter().any(|(p, _)| css_paint::affects_text_size(*p)) {
                // SAFETY: as above.
                unsafe { node::mark_dirty(n) };
            }
            if !all.is_empty() {
                queue(e, n, all);
            }
        } else if moves && !entering {
            let before = node.css.paint.take();
            let now = crate::motion::style_changed(
                &mut e.motion,
                &mut node.css,
                n,
                cascaded.motion.as_ref(),
                before.as_deref().map_or(&[][..], Vec::as_slice),
                changes.clone(),
                whole,
            );
            node.css.paint = before;
            if node.has_measure() && now.iter().any(|(p, _)| css_paint::affects_text_size(*p)) {
                // SAFETY: as above.
                unsafe { node::mark_dirty(n) };
            }
            queue_decided(e, n, &changes, now);
        } else if !changes.is_empty() {
            if node.has_measure()
                && changes
                    .iter()
                    .any(|(p, _)| css_paint::affects_text_size(*p))
            {
                // SAFETY: as above.
                unsafe { node::mark_dirty(n) };
            }
            if whole && let Some(rc) = shared_list {
                queue_shared_changes(e, n, rc, changes);
            } else {
                queue(e, n, changes);
            }
        }
    }
    // Its keyframe animations: a first style starts them too.
    if moves {
        if crate::motion::animations_changed(
            &mut e.motion,
            &mut node.css,
            n,
            cascaded.keyframes.as_ref(),
        ) {
            // SAFETY: as above.
            unsafe { node::touch(n) };
        }
        if crate::motion::has_records(&node.css) {
            queue_once(e, n);
        }
    }
    // SAFETY: as above.
    unsafe { crate::stacking::set_z(e, n, cascaded.z_index) };
    // SAFETY: as above.
    let node = unsafe { node::at(n) };
    if cascaded.order != node.css.order() {
        node.css.set_order(cascaded.order);
        // `order` orders an item's painting too.
        crate::stacking::mark(e, node.parent);
        if !node.parent.is_null() {
            // The parent's layout children sorted again; a `display: contents` parent's are its own parent's.
            // SAFETY: as above.
            unsafe { node::relist(node.parent) };
        }
    }
    let vars = &cascaded.vars;
    let inherited_changed = !same_vars(e, vars, &node.css.vars)
        || cascaded.em != node.css.em
        || paint_inherited_changed;
    node.css.vars = vars.clone();
    node.css.em = cascaded.em;
    // An id stands for the values handed down, which never change under it: a node that hands
    // down what it did keeps its id, so its children aren't styled again for nothing.
    if inherited_changed {
        node.css.style_id = id;
    }
    // Its layout properties that transition: laid out in flight (`motion_layout`).
    let target = if moves {
        let scale = node.scale;
        crate::motion_layout::changed(
            &mut e.motion,
            &mut e.calcs,
            &mut node.css,
            n,
            entering,
            // A node that starts being rendered transitions from its `@starting-style`.
            cascaded
                .starting
                .as_ref()
                .map(|s| &s.layout[..])
                .filter(|l| entering && !hidden && !l.is_empty()),
            target,
            scale,
            cascaded.important,
        )
    } else {
        if node.css.has_motion() {
            crate::motion_layout::dropped(&mut e.motion, &mut e.calcs, &mut node.css, n);
        }
        target
    };
    if !old_calcs.is_empty() {
        e.calcs.release(old_calcs);
    }
    // Its text metrics that transition or animate: stepped through its cascade.
    if moves {
        crate::motion_metrics::changed(
            &mut e.motion,
            &mut node.css,
            n,
            entering || hidden,
            cascaded.metrics.as_ref(),
        );
    }
    // `display: contents`: no box of its own (`crate::node::Node::layout_children`). Where CSS makes it something else:
    // `none` on a replaced element or a form control (an image, a text field; CSS Display 3 §2.5), a box of its own on
    // a text (its text would be an anonymous box of the parent: for one text leaf, the same box), a scroll view and the
    // root (a departure for the scroll view; the root is `block` in CSS).
    let element = node.css.element;
    let replaced = element == Some(css_schema::catalog::component::IMAGE)
        || element == Some(css_schema::catalog::component::TEXT_FIELD);
    let target = match target {
        Some(t) if cascaded.contents && replaced => {
            let mut none = t.to_style();
            none.display = taffy::Display::None;
            Some(Rc::new(taffy::LayoutStyle::from_style(none)))
        }
        t => t,
    };
    let contents = cascaded.contents
        && !replaced
        && !node.parent.is_null()
        && !node.has_measure()
        && element != Some(css_schema::catalog::component::SCROLL);
    if cascaded.contains_oof != node.css.contains_oof() {
        node.css.set(crate::node::CssNode::CONTAINS_OOF, cascaded.contains_oof);
        // Its out-of-flow descendants are laid out against it, or no more.
        // SAFETY: as above.
        unsafe { node::mark_dirty(n) };
    }
    if cascaded.locks != node.css.locks() {
        node.css.set(crate::node::CssNode::LOCK_X, cascaded.locks.0);
        node.css.set(crate::node::CssNode::LOCK_Y, cascaded.locks.1);
        // Its content's frame follows (`apply.rs`), also when the layout is the same: to the layout `hidden` and
        // `visible` beside a scrolling axis are one value.
        // SAFETY: as above.
        unsafe { node::touch(n) };
    }
    if contents != node.css.contents() {
        let off_before = crate::stacking::self_off(node);
        node.css.set(crate::node::CssNode::CONTENTS, contents);
        crate::stacking::compute_off(node);
        // SAFETY: as above.
        unsafe {
            node::relist(node.parent);
            crate::stacking::off_changed(e, n, off_before);
        }
        crate::stacking::mark(e, node.parent);
    }
    // SAFETY: as above.
    let node = unsafe { node::at(n) };
    let same = match (&target, &node.css.computed) {
        (Some(a), Some(b)) => Rc::ptr_eq(a, b) || a == b,
        (None, None) => true,
        _ => false,
    };
    if !same {
        node.css.computed = target;
        let has_non_css_below = node.non_css_below > 0;
        let refresh_self = !node.follows_css() || node.effective().is_some();
        // SAFETY: as above.
        unsafe {
            node::mark_dirty(n);
            if refresh_self {
                node::refresh(n);
            }
            if has_non_css_below {
                let mut i = 0;
                while let Some(&c) = node::at(n).layout_children().get(i) {
                    node::refresh(c);
                    i += 1;
                }
            }
        }
    }
    if node.css.watched_vars() {
        e.watchers.mark_dirty(n);
    }
    inherited_changed
}

/// Whether two custom property maps have the same values; a pair of maps compared already in
/// this pass is not compared again.
fn same_vars(e: &mut Engine, new: &Vars, old: &Vars) -> bool {
    if new.ptr_eq(old) {
        return true;
    }
    if let Some((a, b, same)) = &e.vars_compared
        && a.ptr_eq(new)
        && b.ptr_eq(old)
    {
        return *same;
    }
    let same = new == old;
    e.vars_compared = Some((new.clone(), old.clone(), same));
    same
}

/// The declarations an element starts with, before the author's (CSS Cascade 5 §6.1: the user
/// agent origin), as a browser's UA stylesheet gives them: a scroll view is a scroll container
/// (`overflow: auto`), an image clips its picture to its box (HTML's `img { overflow: clip }`).
fn ua_declarations(element: Option<css_schema::ComponentId>) -> &'static [Decl] {
    use css_schema::Overflow;
    use css_schema::catalog::component;
    const SCROLL: &[Decl] = &[
        Decl::Overflow(Overflow::Scroll),
        Decl::OverflowY(Overflow::Scroll),
    ];
    const IMAGE: &[Decl] = &[
        Decl::Overflow(Overflow::Clip),
        Decl::OverflowY(Overflow::Clip),
    ];
    match element {
        Some(c) if c == component::SCROLL => SCROLL,
        Some(c) if c == component::IMAGE => IMAGE,
        _ => &[],
    }
}

/// A scroll view's anonymous content: no element, so no rule reaches it, and no box of its own
/// in the layout (see `Node::layout_children`); the scroll view's inheritance passes through.
///
/// # Safety
///
/// As [`restyle`].
unsafe fn style_anonymous(n: *mut Node, parent: &Inherited) -> bool {
    // SAFETY: the caller's contract.
    let node = unsafe { node::at(n) };
    let inherited_changed = !(parent.vars.ptr_eq(&node.css.vars) || parent.vars == node.css.vars)
        || parent.em != node.css.em
        || match &node.css.paint_inherited {
            Some(p) => !Rc::ptr_eq(p, &parent.paint) && **p != *parent.paint,
            None => true,
        };
    node.css.vars = parent.vars.clone();
    node.css.em = parent.em;
    node.css.paint_inherited = Some(Rc::clone(&parent.paint));
    node.css.set(node::CssNode::NOWRAP, parent.paint.nowrap());
    crate::stacking::compute_off(node);
    node.css.style_id = parent.id;
    inherited_changed
}

/// `inherit` on a layout property that doesn't inherit: the parent's computed value
/// (CSS Cascade 4 §7.3.2). A percentage stays a percentage, of this node's containing block; a
/// `calc()` gets a handle of its own (a handle belongs to one node, see `Cascaded`). `order` is
/// not in the Taffy style: see [`style_one`].
fn inherit(
    style: &mut taffy::Style,
    parent: &taffy::Style,
    prop: css_schema::StyleProp,
    calcs: &mut Calcs,
) {
    use css_schema::StyleProp as P;
    use taffy::{CompactLength, Dimension, LengthPercentage, LengthPercentageAuto};
    let mut own = |c: CompactLength| -> CompactLength {
        if !c.has_calc() {
            return c;
        }
        let Some(e) = calcs.expr(c.calc_value()).cloned() else {
            return c;
        };
        let h = calcs.add(e);
        if c.is_fit_content_calc() {
            CompactLength::fit_content_calc(h)
        } else {
            CompactLength::calc(h)
        }
    };
    // SAFETY (each `from_raw`): the value comes from the same type's `into_raw`, with only its
    // calc handle replaced by another of the same kind.
    macro_rules! dim {
        ($v:expr) => {
            unsafe { Dimension::from_raw(own($v.into_raw())) }
        };
    }
    macro_rules! lp {
        ($v:expr) => {
            unsafe { LengthPercentage::from_raw(own($v.into_raw())) }
        };
    }
    macro_rules! lpa {
        ($v:expr) => {
            unsafe { LengthPercentageAuto::from_raw(own($v.into_raw())) }
        };
    }
    match prop {
        P::Display => style.display = parent.display,
        P::Position => style.position = parent.position,
        P::FlexDirection => style.flex_direction = parent.flex_direction,
        P::FlexWrap => style.flex_wrap = parent.flex_wrap,
        P::JustifyContent => style.justify_content = parent.justify_content,
        P::AlignItems => style.align_items = parent.align_items,
        P::AlignSelf => style.align_self = parent.align_self,
        P::AlignContent => style.align_content = parent.align_content,
        P::JustifyItems => style.justify_items = parent.justify_items,
        P::JustifySelf => style.justify_self = parent.justify_self,
        P::FlexGrow => style.flex_grow = parent.flex_grow,
        P::FlexShrink => style.flex_shrink = parent.flex_shrink,
        P::FlexBasis => style.flex_basis = dim!(parent.flex_basis),
        P::RowGap => style.gap.height = lp!(parent.gap.height),
        P::ColumnGap => style.gap.width = lp!(parent.gap.width),
        P::Width => style.size.width = dim!(parent.size.width),
        P::Height => style.size.height = dim!(parent.size.height),
        P::MinWidth => style.min_size.width = lpa!(parent.min_size.width),
        P::MinHeight => style.min_size.height = lpa!(parent.min_size.height),
        P::MaxWidth => style.max_size.width = lpa!(parent.max_size.width),
        P::MaxHeight => style.max_size.height = lpa!(parent.max_size.height),
        P::AspectRatio => style.aspect_ratio = parent.aspect_ratio,
        P::PaddingTop => style.padding.top = lp!(parent.padding.top),
        P::PaddingRight => style.padding.right = lp!(parent.padding.right),
        P::PaddingBottom => style.padding.bottom = lp!(parent.padding.bottom),
        P::PaddingLeft => style.padding.left = lp!(parent.padding.left),
        P::MarginTop => style.margin.top = lpa!(parent.margin.top),
        P::MarginRight => style.margin.right = lpa!(parent.margin.right),
        P::MarginBottom => style.margin.bottom = lpa!(parent.margin.bottom),
        P::MarginLeft => style.margin.left = lpa!(parent.margin.left),
        P::Top => style.inset.top = lpa!(parent.inset.top),
        P::Right => style.inset.right = lpa!(parent.inset.right),
        P::Bottom => style.inset.bottom = lpa!(parent.inset.bottom),
        P::Left => style.inset.left = lpa!(parent.inset.left),
        P::OverflowX => style.overflow.x = parent.overflow.x,
        P::OverflowY => style.overflow.y = parent.overflow.y,
        P::BorderTopWidth => style.border.top = parent.border.top,
        P::BorderRightWidth => style.border.right = parent.border.right,
        P::BorderBottomWidth => style.border.bottom = parent.border.bottom,
        P::BorderLeftWidth => style.border.left = parent.border.left,
        P::BoxSizing => style.box_sizing = parent.box_sizing,
        P::GridTemplateColumns => {
            style.grid_template_columns = parent.grid_template_columns.clone();
            style.grid_template_column_names = parent.grid_template_column_names.clone();
            own_tracks(&mut style.grid_template_columns, &mut own);
        }
        P::GridTemplateRows => {
            style.grid_template_rows = parent.grid_template_rows.clone();
            style.grid_template_row_names = parent.grid_template_row_names.clone();
            own_tracks(&mut style.grid_template_rows, &mut own);
        }
        P::GridTemplateAreas => style.grid_template_areas = parent.grid_template_areas.clone(),
        P::GridAutoRows => {
            style.grid_auto_rows = parent.grid_auto_rows.clone();
            for t in &mut style.grid_auto_rows {
                own_track(t, &mut own);
            }
        }
        P::GridAutoColumns => {
            style.grid_auto_columns = parent.grid_auto_columns.clone();
            for t in &mut style.grid_auto_columns {
                own_track(t, &mut own);
            }
        }
        P::GridAutoFlow => style.grid_auto_flow = parent.grid_auto_flow,
        P::GridColumnStart => style.grid_column.start = parent.grid_column.start.clone(),
        P::GridColumnEnd => style.grid_column.end = parent.grid_column.end.clone(),
        P::GridRowStart => style.grid_row.start = parent.grid_row.start.clone(),
        P::GridRowEnd => style.grid_row.end = parent.grid_row.end.clone(),
        _ => {
            // A layout property this engine reads from elsewhere (`order`, `container-*`), or a
            // visual one (painting): nothing to inherit into the layout style.
        }
    }
}

/// A grid template's tracks with their `calc()` handles made the node's own.
fn own_tracks(
    tracks: &mut [taffy::GridTemplateComponent<String>],
    own: &mut impl FnMut(taffy::CompactLength) -> taffy::CompactLength,
) {
    for c in tracks {
        match c {
            taffy::GridTemplateComponent::Single(t) => own_track(t, own),
            taffy::GridTemplateComponent::Repeat(r) => {
                for t in &mut r.tracks {
                    own_track(t, own);
                }
            }
        }
    }
}

/// A track with its `calc()` handles made the node's own.
fn own_track(
    t: &mut taffy::TrackSizingFunction,
    own: &mut impl FnMut(taffy::CompactLength) -> taffy::CompactLength,
) {
    // SAFETY: as in `inherit`.
    unsafe {
        t.min = taffy::MinTrackSizingFunction::from_raw(own(t.min.into_raw()));
        t.max = taffy::MaxTrackSizingFunction::from_raw(own(t.max.into_raw()));
    }
}

// ---------------------------------------------------------------------------------------------
// Paint delivery.

/// Full box geometry key for caching [`css_paint::BoxNeeds::All`] results.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct BoxGeomKey {
    size: (u32, u32),
    border: [u32; 4],
    padding: [u32; 4],
    margin: [u32; 4],
    scale: u32,
    clips: bool,
}

impl BoxGeomKey {
    #[inline]
    fn of(g: &css_paint::Geom) -> Self {
        Self {
            size: (g.size.0.to_bits(), g.size.1.to_bits()),
            border: g.border.map(f32::to_bits),
            padding: g.padding.map(f32::to_bits),
            margin: g.margin.map(f32::to_bits),
            scale: g.scale.to_bits(),
            clips: g.clips,
        }
    }
}

/// Per-`PaintInput` cache of resolved box paint lists and lazily encoded wire bytes, shared across
/// every node that shares this `Cascaded` / `PaintInput`.
#[derive(Default, Debug)]
struct PaintBoxCache {
    /// For `BoxNeeds::Radii` + `RadiiSpec::Fixed` when `is_unclamped(size)` holds.
    unclamped: Option<(Rc<PaintList>, Option<Rc<[u8]>>)>,
    /// 1-slot cache for `BoxNeeds::Radii` when clamped or `RadiiSpec::Dynamic` (e.g. `50%`).
    last_radii: Option<((u32, u32), Rc<PaintList>, Option<Rc<[u8]>>)>,
    /// 1-slot cache for `BoxNeeds::All`, keyed by full [`BoxGeomKey`].
    last_box: Option<(BoxGeomKey, Rc<PaintList>, Option<Rc<[u8]>>)>,
}

/// What computing a node's paint in its laid-out box needs (`css_paint::compute_in_box`).
#[derive(Debug)]
pub(crate) struct PaintInput {
    kind: css_paint::NodeKind,
    decls: Vec<Decl>,
    parent: css_paint::Inherited,
    lens: Lens,
    /// When only the radii need the box (`css_paint::BoxNeeds::Radii`): the paint computed
    /// before layout, which the used radii complete (`css_paint::with_radii_for_size`).
    before: Option<PaintList>,
    /// A text field's `::placeholder` records (style 194), which don't depend on the box.
    part: Option<css_paint::StyleValue>,
    /// Pre-parsed corner radii when `before.is_some()`.
    radii: Option<css_paint::RadiiSpec>,
    /// Cached `(PaintList, wire bytes)` across nodes sharing this `PaintInput`.
    cache: RefCell<PaintBoxCache>,
}

impl Clone for PaintInput {
    fn clone(&self) -> Self {
        Self {
            kind: self.kind,
            decls: self.decls.clone(),
            parent: self.parent.clone(),
            lens: self.lens,
            before: self.before.clone(),
            part: self.part.clone(),
            radii: self.radii.clone(),
            cache: RefCell::new(PaintBoxCache::default()),
        }
    }
}

impl PaintInput {
    /// The declaration that gives `prop` its value: the last one of it.
    fn declared(&self, prop: css_schema::StyleProp) -> Option<&Decl> {
        self.decls.iter().rev().find(|d| d.prop() == prop)
    }

    /// Whether everything a declaration is computed against is the same: the font size and
    /// the units' environment, the node's kind and what it inherits.
    fn context_eq(&self, other: &PaintInput) -> bool {
        self.kind == other.kind && self.lens == other.lens && self.parent == other.parent
    }

    /// Resolves this input at `geom`, caching `Rc<PaintList>` (and lazily encoding `Rc<[u8]>` only
    /// when `need_bytes` is true) across nodes sharing this `PaintInput`. Never holds `self.cache`
    /// borrowed across `ENGINE.with` or host calls.
    fn resolve_cached(
        &self,
        geom: css_paint::Geom,
        need_bytes: bool,
    ) -> (Rc<PaintList>, Option<Rc<[u8]>>) {
        let ensure_bytes = |slot: &mut Option<Rc<[u8]>>, list: &PaintList| -> Option<Rc<[u8]>> {
            if !need_bytes {
                return None;
            }
            if let Some(b) = slot {
                return Some(Rc::clone(b));
            }
            let b: Rc<[u8]> = Rc::from(css_paint::encode(list));
            *slot = Some(Rc::clone(&b));
            Some(b)
        };
        if let Some(before) = &self.before {
            if let Some(css_paint::RadiiSpec::Fixed { raw, .. }) = &self.radii {
                if self.radii.as_ref().is_some_and(|r| r.is_unclamped(geom.size)) {
                    {
                        let mut cache = self.cache.borrow_mut();
                        if let Some((list, bytes)) = &mut cache.unclamped {
                            let b = ensure_bytes(bytes, list);
                            return (Rc::clone(list), b);
                        }
                    }
                    let radii = css_paint::RadiiSpec::resolve_fixed(raw, geom.size);
                    let list = Rc::new(css_paint::merge_radii(before, radii));
                    let bytes: Option<Rc<[u8]>> =
                        need_bytes.then(|| Rc::from(css_paint::encode(&list)));
                    self.cache.borrow_mut().unclamped = Some((Rc::clone(&list), bytes.clone()));
                    return (list, bytes);
                }
                let sk = (geom.size.0.to_bits(), geom.size.1.to_bits());
                {
                    let mut cache = self.cache.borrow_mut();
                    if let Some((k, list, bytes)) = &mut cache.last_radii
                        && *k == sk
                    {
                        let b = ensure_bytes(bytes, list);
                        return (Rc::clone(list), b);
                    }
                }
                let radii = css_paint::RadiiSpec::resolve_fixed(raw, geom.size);
                let list = Rc::new(css_paint::merge_radii(before, radii));
                let bytes: Option<Rc<[u8]>> =
                    need_bytes.then(|| Rc::from(css_paint::encode(&list)));
                self.cache.borrow_mut().last_radii = Some((sk, Rc::clone(&list), bytes.clone()));
                return (list, bytes);
            }
            let sk = (geom.size.0.to_bits(), geom.size.1.to_bits());
            {
                let mut cache = self.cache.borrow_mut();
                if let Some((k, list, bytes)) = &mut cache.last_radii
                    && *k == sk
                {
                    let b = ensure_bytes(bytes, list);
                    return (Rc::clone(list), b);
                }
            }
            let env = css_paint::PaintEnv { lens: self.lens };
            let radii = css_paint::radii_for_size(&self.decls, &self.parent, &env, geom.size);
            let list = Rc::new(css_paint::merge_radii(before, radii));
            let bytes: Option<Rc<[u8]>> = need_bytes.then(|| Rc::from(css_paint::encode(&list)));
            self.cache.borrow_mut().last_radii = Some((sk, Rc::clone(&list), bytes.clone()));
            return (list, bytes);
        }

        let gk = BoxGeomKey::of(&geom);
        {
            let mut cache = self.cache.borrow_mut();
            if let Some((k, list, bytes)) = &mut cache.last_box
                && *k == gk
            {
                let b = ensure_bytes(bytes, list);
                return (Rc::clone(list), b);
            }
        }
        let mut list = ENGINE.with(|e| {
            let e = e.borrow();
            let images = e
                .sheet
                .as_ref()
                .map_or(&[][..], |s| &s.stylesheet().images[..]);
            let env = css_paint::PaintEnv { lens: self.lens };
            let paint = css_paint::Paint { geom, images };
            css_paint::compute_in_box(self.kind, &self.decls, &self.parent, &env, &paint).0
        });
        if let Some(v) = &self.part {
            list.push((css_schema::StyleProp::Placeholder, v.clone()));
            list.sort_by_key(|(p, _)| p.code());
        }
        let list = Rc::new(list);
        let bytes: Option<Rc<[u8]>> = need_bytes.then(|| Rc::from(css_paint::encode(&list)));
        self.cache.borrow_mut().last_box = Some((gk, Rc::clone(&list), bytes.clone()));
        (list, bytes)
    }
}

/// The paint kind of a node: its element, or a text for one of NitroUI's measured views.
/// The records of a text field's `::placeholder` (CSS Pseudo 4 §4.5): the field's part rules in
/// cascade order, with the properties the part takes (`StylePart::takes`), computed against the
/// field's own values (the part inherits from it). Only what those rules declare: the platform's
/// placeholder keeps its own look otherwise (its gray, not the field's color). `None` for none.
fn placeholder(
    sheet: &Sheet,
    applying: &[u32],
    vars: &Vars,
    dark: bool,
    field: &css_paint::Inherited,
    env: &css_paint::PaintEnv,
) -> Option<css_paint::StyleValue> {
    use css_schema::StylePart;
    let rules = &sheet.stylesheet().rules;
    let of_part = |i: &&u32| {
        let r = &rules[**i as usize];
        !r.starting
            && !r.exit
            && r.selector.subject.pseudo.iter().any(|p| {
                matches!(p.known(), Some(css_schema::Pseudo::Part(StylePart::Placeholder)))
            })
    };
    let mut parts: Vec<&u32> = applying.iter().filter(of_part).collect();
    if parts.is_empty() {
        return None;
    }
    // Normal declarations in cascade order, then the important ones (as a node's).
    let (normal, mut important): (Vec<&u32>, Vec<&u32>) =
        parts.drain(..).partition(|i| !rules[**i as usize].important);
    important.sort_by_key(|i| {
        let (layer, specificity, source) = sheet.cascade_key(**i);
        (Reverse(layer), specificity, source)
    });
    let decls: Vec<Decl> = normal
        .into_iter()
        .chain(important)
        .flat_map(|i| rules[*i as usize].decls.iter().filter_map(|d| d.known()))
        .filter(|d| StylePart::Placeholder.takes(d.prop()))
        .cloned()
        .collect();
    if decls.is_empty() {
        return None;
    }
    let declared: Vec<css_schema::StyleProp> = decls.iter().map(Decl::prop).collect();
    let resolved = css_vars::resolve(&decls, vars, dark);
    let (list, _) = css_paint::compute(css_paint::NodeKind::Text, &resolved.decls, field, env);
    let own: Vec<_> = list.into_iter().filter(|(p, _)| declared.contains(p)).collect();
    (!own.is_empty()).then(|| css_paint::StyleValue::Records(own.into()))
}

fn paint_kind(node: &Node) -> css_paint::NodeKind {
    use css_schema::catalog::component;
    match node.css.element {
        Some(c) if c == component::TEXT && node.css.run() => css_paint::NodeKind::Run,
        Some(c) if c == component::TEXT => css_paint::NodeKind::Text,
        Some(c) if c == component::TEXT_FIELD => css_paint::NodeKind::TextField,
        Some(c) if c == component::SCROLL => css_paint::NodeKind::Scroll,
        Some(c) if c == component::IMAGE => css_paint::NodeKind::Image,
        Some(_) => css_paint::NodeKind::Box,
        None if node.has_measure() => css_paint::NodeKind::Text,
        None => css_paint::NodeKind::Box,
    }
}

/// Leaves out the properties the node's inline paint sets: they are NitroUI's.
fn without_inline(list: &mut PaintList, inline: &[css_schema::StyleProp]) {
    if !inline.is_empty() {
        list.retain(|(p, _)| !inline.contains(p));
    }
}

/// Folds changes into an `Option<Rc<PaintList>>` via copy-on-write: a `Null` removes the property.
fn fold(
    paint: &mut Option<Rc<PaintList>>,
    changes: &[(css_schema::StyleProp, css_paint::StyleValue)],
) {
    if changes.is_empty() {
        return;
    }
    let list = Rc::make_mut(paint.get_or_insert_with(|| Rc::new(PaintList::new())));
    for (p, v) in changes {
        list.retain(|(q, _)| q != p);
        if *v != css_paint::StyleValue::Null {
            list.push((*p, v.clone()));
        }
    }
    list.sort_by_key(|(p, _)| p.code());
    if list.is_empty() {
        *paint = None;
    }
}

/// Pending paint queued for a node in `Engine::paint_pending`.
enum PendingPaint {
    /// Sorted `PaintList` with pre-encoded wire bytes (zero clones, sort, or encode).
    Shared(Rc<PaintList>, Rc<[u8]>),
    /// Diffed or merged pending records.
    Owned(PaintList),
}

enum PaintBatchPayload {
    Shared(Rc<PaintList>, Rc<[u8]>),
    Owned {
        records: PaintList,
        offset: usize,
        len: usize,
    },
    Resized,
}

struct PaintBatchEntry {
    node: *mut Node,
    target: *mut std::ffi::c_void,
    payload: PaintBatchPayload,
}

#[derive(Default)]
struct PaintBatch {
    entries: Vec<PaintBatchEntry>,
    owned_buf: Vec<u8>,
    items_scratch: Vec<NUCPaintItem>,
    missed_scratch: Vec<u32>,
}

impl PaintBatch {
    fn clear(&mut self) {
        self.entries.clear();
        self.owned_buf.clear();
        self.items_scratch.clear();
    }
}

impl PendingPaint {
    fn is_empty(&self) -> bool {
        match self {
            PendingPaint::Shared(list, _) => list.is_empty(),
            PendingPaint::Owned(list) => list.is_empty(),
        }
    }

    fn make_owned(&mut self) -> &mut PaintList {
        if let PendingPaint::Shared(list, _) = self {
            *self = PendingPaint::Owned((**list).clone());
        }
        match self {
            PendingPaint::Owned(list) => list,
            PendingPaint::Shared(..) => unreachable!(),
        }
    }
}

/// Inserts pending paint entries into `Engine::paint_pending` and sets `CssNode::PAINT_PENDING`.
/// Returns whether the node had no pending paint before this call.
fn push_paint_pending(
    e: &mut Engine,
    n: *mut Node,
    css: &mut node::CssNode,
    items: impl IntoIterator<Item = (css_schema::StyleProp, css_paint::StyleValue)>,
) -> bool {
    let was_empty = !css.has_paint_pending();
    let mut it = items.into_iter().peekable();
    if it.peek().is_none() {
        return was_empty;
    }
    let entry = e
        .paint_pending
        .entry(n as usize)
        .or_insert_with(|| PendingPaint::Owned(Vec::new()));
    let pending = entry.make_owned();
    for (p, v) in it {
        if let Some(slot) = pending.iter_mut().find(|(q, _)| *q == p) {
            slot.1 = v;
        } else {
            pending.push((p, v));
        }
    }
    css.set_paint_pending(true);
    was_empty
}

/// Adds pending paint entries for `n` through the unified `Engine::paint_pending` API.
pub(crate) fn add_paint_pending(
    n: *mut Node,
    css: &mut node::CssNode,
    items: impl IntoIterator<Item = (css_schema::StyleProp, css_paint::StyleValue)>,
) {
    ENGINE.with(|e| {
        push_paint_pending(&mut e.borrow_mut(), n, css, items);
    });
}

/// First-style fast path: shares `Cascaded::list` and pre-encoded wire bytes with zero `Vec`
/// clone, sort, or encode when no other pending records exist on `n`.
fn queue_shared_fresh(e: &mut Engine, n: *mut Node, cascaded: &Cascaded) {
    // SAFETY: the restyle pass's contract.
    let css = &mut unsafe { node::at(n) }.css;
    css.paint = Some(Rc::clone(&cascaded.list));
    if css.bits & (node::CssNode::RUN | node::CssNode::RUNS) != 0 {
        crate::runs::changed(e, n);
    }
    if css.values_only() {
        return;
    }
    if !css.has_paint_pending() {
        e.paint_pending.insert(
            n as usize,
            PendingPaint::Shared(Rc::clone(&cascaded.list), cascaded.encoded_bytes()),
        );
        css.set_paint_pending(true);
        e.paint_queue.push(n);
    } else {
        let was_empty = push_paint_pending(e, n, css, cascaded.list.iter().cloned());
        if was_empty {
            e.paint_queue.push(n);
        }
    }
}

/// Whole-list restyle fast path: replaces `css.paint` with a shared `Rc<PaintList>` and queues the diff.
fn queue_shared_changes(e: &mut Engine, n: *mut Node, shared: &Rc<PaintList>, changes: PaintList) {
    // SAFETY: the restyle pass's contract.
    let css = &mut unsafe { node::at(n) }.css;
    css.paint = (!shared.is_empty()).then(|| Rc::clone(shared));
    if css.bits & (node::CssNode::RUN | node::CssNode::RUNS) != 0 {
        crate::runs::changed(e, n);
    }
    if css.values_only() {
        return;
    }
    let was_empty = push_paint_pending(e, n, css, changes);
    if was_empty {
        e.paint_queue.push(n);
    }
}

/// Queues changes for a node: they update what the node was sent and wait for delivery.
fn queue(e: &mut Engine, n: *mut Node, changes: PaintList) {
    // SAFETY: the restyle pass's contract.
    let css = &mut unsafe { node::at(n) }.css;
    fold(&mut css.paint, &changes);
    // A run's styles go out in its text's runs; a text's own styles are what its runs differ from.
    if css.bits & (node::CssNode::RUN | node::CssNode::RUNS) != 0 {
        crate::runs::changed(e, n);
    }
    if css.values_only() {
        return;
    }
    let was_empty = push_paint_pending(e, n, css, changes);
    if was_empty {
        e.paint_queue.push(n);
    }
}

/// Queues a value the engine computes from the tree rather than from the node's declarations (its
/// place among its siblings, how it takes presses): it is not part of `paint`, which the node's own
/// styles are diffed against, so no restyle resets it.
pub(crate) fn queue_engine_value(
    e: &mut Engine,
    n: *mut Node,
    p: css_schema::StyleProp,
    v: css_paint::StyleValue,
) {
    // SAFETY: the caller's contract: a live node of this thread.
    let css = &mut unsafe { node::at(n) }.css;
    if css.values_only() {
        return;
    }
    // On the queue already: with pending paint, or for its motion records (`queue_once`).
    let queued = css.motion().is_some_and(|m| m.queued);
    let was_empty = push_paint_pending(e, n, css, std::iter::once((p, v)));
    if was_empty && !queued {
        e.paint_queue.push(n);
    }
}

/// Puts a node with motion state on the paint queue, unless it is there: for its pending paint
/// (`queue`), or since the queue last went out (`NodeMotion::queued`; its records alone don't
/// show in its pending paint). The queue is never searched for it.
fn queue_once(e: &mut Engine, n: *mut Node) {
    // SAFETY: the restyle pass's contract.
    let css = &mut unsafe { node::at(n) }.css;
    if css.values_only() {
        return;
    }
    let queued = match css.motion_mut() {
        Some(m) => std::mem::replace(&mut m.queued, true),
        None => false,
    };
    if !css.has_paint_pending() && !queued {
        e.paint_queue.push(n);
    }
}

/// Queues the changes of a style change that motion decided on: all of `changes` are what the
/// node's styles are now, `now` of them go to the painter (the others are held by a
/// transition), and the node is delivered even with nothing to paint when it has motion
/// records.
fn queue_decided(e: &mut Engine, n: *mut Node, changes: &PaintList, now: PaintList) {
    // SAFETY: the restyle pass's contract.
    let css = &mut unsafe { node::at(n) }.css;
    fold(&mut css.paint, changes);
    if now.is_empty() && !crate::motion::has_records(css) {
        return;
    }
    queue_once(e, n);
    // SAFETY: as above.
    let css = &mut unsafe { node::at(n) }.css;
    push_paint_pending(e, n, css, now);
}

/// Returns `failed` to `Engine::paint_pending` (merging beneath any entries added re-entrantly
/// during the host callback) and re-queues `n` for the next solve or `nuc_deliver_held`.
///
/// # Safety
///
/// `n` is live, on this thread; no engine borrow is held.
unsafe fn requeue_failed_paint(n: *mut Node, failed: PendingPaint) {
    ENGINE.with(|e| {
        let mut e = e.borrow_mut();
        match e.paint_pending.entry(n as usize) {
            std::collections::hash_map::Entry::Vacant(slot) => {
                slot.insert(failed);
            }
            std::collections::hash_map::Entry::Occupied(mut slot) => {
                let existing = slot.get_mut();
                if existing.is_empty() {
                    *existing = failed;
                } else {
                    let dst = existing.make_owned();
                    match failed {
                        PendingPaint::Shared(list, _) => {
                            for (p, v) in list.iter() {
                                if !dst.iter().any(|(q, _)| *q == *p) {
                                    dst.push((*p, v.clone()));
                                }
                            }
                        }
                        PendingPaint::Owned(list) => {
                            for (p, v) in list {
                                if !dst.iter().any(|(q, _)| *q == p) {
                                    dst.push((p, v));
                                }
                            }
                        }
                    }
                }
            }
        }
        // SAFETY: as above.
        unsafe { node::at(n) }.css.set_paint_pending(true);
        if !e.paint_queue.contains(&n) {
            e.paint_queue.push(n);
        }
    });
}

/// Encodes `records` into `Engine::encode_scratch`, delivers via `painter.paint` with no engine
/// borrow held, and returns the scratch buffer to `Engine`.
///
/// # Safety
///
/// `n` is live, on this thread; `owner` is its frame owner; no engine borrow is held.
unsafe fn encode_and_paint(
    painter: Painter,
    n: *mut Node,
    owner: *mut std::ffi::c_void,
    records: &[(css_schema::StyleProp, css_paint::StyleValue)],
) -> bool {
    let mut buf = ENGINE.with(|e| std::mem::take(&mut e.borrow_mut().encode_scratch));
    buf.clear();
    css_paint::encode_into(records, &mut buf);
    // SAFETY: the caller's contract; no engine borrow held across host callback.
    let ok = unsafe { painter.paint(n, owner, &buf) };
    ENGINE.with(|e| {
        let mut e = e.borrow_mut();
        if buf.capacity() >= e.encode_scratch.capacity() {
            e.encode_scratch = buf;
        }
    });
    ok
}

/// Delivers a node's pending paint to the painter, if it has one and the node has an owner;
/// its motion records go to the animator first.
///
/// # Safety
///
/// `n` is live, on this thread; no engine borrow is held.
pub(crate) unsafe fn deliver(n: *mut Node) {
    // SAFETY: the caller's contract.
    let node = unsafe { node::at(n) };
    if !node.css.has_paint_pending() && !node.css.has_motion() {
        return;
    }
    let Some(painter) = painter() else { return };
    let Some(sink) = node.sink else { return };
    // SAFETY: the caller's contract; `sink.context` is the node's owner.
    if node.css.has_motion() && !unsafe { crate::motion::deliver(n, sink.context) } {
        // The host found no view for the node: its records and its paint wait together.
        ENGINE.with(|e| {
            let mut e = e.borrow_mut();
            if !e.paint_queue.contains(&n) {
                e.paint_queue.push(n);
            }
        });
        return;
    }
    if !node.css.has_paint_pending() {
        return;
    }
    let pending = ENGINE.with(|e| e.borrow_mut().paint_pending.remove(&(n as usize)));
    node.css.set_paint_pending(false);
    let Some(pending) = pending else {
        return;
    };
    if pending.is_empty() {
        return;
    }
    match pending {
        PendingPaint::Shared(list, bytes) => {
            // SAFETY: the caller's contract; no engine borrow held across host callback.
            if unsafe { painter.paint(n, sink.context, &bytes) } {
                // SAFETY: as above.
                unsafe { node::at(n) }.css.set_painted(true);
            } else {
                // SAFETY: as above.
                unsafe { requeue_failed_paint(n, PendingPaint::Shared(list, bytes)) };
            }
        }
        PendingPaint::Owned(mut records) => {
            records.sort_by_key(|(p, _)| p.code());
            // SAFETY: the caller's contract; no engine borrow held across host callback.
            if unsafe { encode_and_paint(painter, n, sink.context, &records) } {
                // SAFETY: as above.
                unsafe { node::at(n) }.css.set_painted(true);
            } else {
                // SAFETY: as above.
                unsafe { requeue_failed_paint(n, PendingPaint::Owned(records)) };
            }
        }
    }
}

/// The paint held for nodes whose view the painter didn't find, delivered again outside a solve
/// (`nuc_deliver_held`).
///
/// # Safety
///
/// On the UI thread, outside a layout.
pub(crate) unsafe fn deliver_held() {
    crate::ffi::drain_destroys();
    // SAFETY: the caller's contract.
    unsafe {
        deliver_tracked();
        deliver_queued();
        crate::motion::reschedule();
        crate::values::flush_watchers();
    }
}

/// Attaches native `:active` / `:hover` observers to queued views whose nodes match state rules.
///
/// # Safety
///
/// Every queued node is live (nodes are forgotten on destroy), on this thread, outside an engine
/// borrow.
unsafe fn deliver_tracked() {
    let Some(tracker) = state_tracker() else {
        return;
    };
    let queued = ENGINE.with(|e| std::mem::take(&mut e.borrow_mut().track_queue));
    if queued.is_empty() {
        return;
    }
    let mut held: Vec<*mut Node> = Vec::new();
    for n in queued {
        // SAFETY: the caller's contract.
        let node = unsafe { node::at(n) };
        node.css.set(node::CssNode::TRACK_QUEUED, false);
        if node.css.state_tracked() {
            continue;
        }
        let states = ENGINE.with(|e| {
            let states = node_states_in(&mut e.borrow_mut(), &node.css);
            u8::try_from(states & (State::PRESSED | State::HOVER)).unwrap_or(0)
        });
        if states == 0 {
            continue;
        }
        let ok = match tracker {
            StateTracker::Owner(f) => match node.sink {
                Some(sink) => {
                    // SAFETY: `sink.context` is the node's owner, `n` is live on this thread.
                    unsafe { f(sink.context, n, states) }
                }
                None => false,
            },
            StateTracker::Node(f) => {
                // SAFETY: `n` is live on this thread.
                unsafe { f(n, states) }
            }
        };
        if ok {
            node.css.set(node::CssNode::STATE_TRACKED, true);
        } else {
            held.push(n);
        }
    }
    if !held.is_empty() {
        ENGINE.with(|e| {
            let mut e = e.borrow_mut();
            for n in held {
                // SAFETY: `n` is live on this thread.
                let node = unsafe { node::at(n) };
                if !node.css.state_tracked() && !node.css.track_queued() {
                    node.css.set(node::CssNode::TRACK_QUEUED, true);
                    e.track_queue.push(n);
                }
            }
        });
    }
}

/// Appends a pending paint item to `Engine::paint_batch` (`sort_owned`: sort `Owned` records
/// by `StyleProp::code` before encoding).
fn push_batch_paint(
    painter: Painter,
    n: *mut Node,
    owner: *mut std::ffi::c_void,
    pending: PendingPaint,
    sort_owned: bool,
) {
    let target = painter.target(n, owner);
    match pending {
        PendingPaint::Shared(list, bytes) => {
            if bytes.is_empty() {
                return;
            }
            ENGINE.with(|e| {
                e.borrow_mut().paint_batch.entries.push(PaintBatchEntry {
                    node: n,
                    target,
                    payload: PaintBatchPayload::Shared(list, bytes),
                });
            });
        }
        PendingPaint::Owned(mut records) => {
            if records.is_empty() {
                return;
            }
            if sort_owned {
                records.sort_by_key(|(p, _)| p.code());
            }
            ENGINE.with(|e| {
                let mut e = e.borrow_mut();
                let batch = &mut e.paint_batch;
                let offset = batch.owned_buf.len();
                css_paint::encode_into(&records, &mut batch.owned_buf);
                let len = batch.owned_buf.len() - offset;
                if len == 0 {
                    return;
                }
                batch.entries.push(PaintBatchEntry {
                    node: n,
                    target,
                    payload: PaintBatchPayload::Owned {
                        records,
                        offset,
                        len,
                    },
                });
            });
        }
    }
}

/// Appends a `resized` notification (`records == NULL, length == 0`) to `Engine::paint_batch`.
fn push_batch_resized(painter: Painter, n: *mut Node, owner: *mut std::ffi::c_void) {
    let target = painter.target(n, owner);
    ENGINE.with(|e| {
        e.borrow_mut().paint_batch.entries.push(PaintBatchEntry {
            node: n,
            target,
            payload: PaintBatchPayload::Resized,
        });
    });
}

/// Flushes every queued paint and resize item in `Engine::paint_batch` in one host callback, with
/// no `Engine` borrow held across the callback (re-entrancy safe). Nodes destroyed while the host
/// callback runs are recorded in `Engine::flush_forgotten` by `forget()` and skipped on return.
///
/// # Safety
///
/// Every node queued in `Engine::paint_batch` is live on entry (destroyed nodes are removed in
/// `forget`), on this thread, outside any `Engine` borrow.
pub(crate) unsafe fn flush_paint_batch() {
    let has_entries = ENGINE.with(|e| !e.borrow().paint_batch.entries.is_empty());
    if !has_entries {
        return;
    }
    let mut batch = ENGINE.with(|e| std::mem::take(&mut e.borrow_mut().paint_batch));
    let Some(painter) = painter() else {
        for entry in batch.entries.drain(..) {
            match entry.payload {
                PaintBatchPayload::Resized => {}
                PaintBatchPayload::Shared(list, bytes) => {
                    // SAFETY: the caller's contract.
                    unsafe { requeue_failed_paint(entry.node, PendingPaint::Shared(list, bytes)) };
                }
                PaintBatchPayload::Owned { records, .. } => {
                    // SAFETY: the caller's contract.
                    unsafe { requeue_failed_paint(entry.node, PendingPaint::Owned(records)) };
                }
            }
        }
        batch.clear();
        restore_paint_batch(batch);
        return;
    };
    let use_batch = painter.has_batch();
    batch.items_scratch.clear();
    if use_batch {
        batch.items_scratch.reserve(batch.entries.len());
        for entry in &batch.entries {
            match &entry.payload {
                PaintBatchPayload::Shared(_, bytes) => {
                    crate::trace::count!(crate::trace::Counter::PaintBuffers);
                    crate::trace::count!(crate::trace::Counter::PaintBytes, bytes.len());
                    batch.items_scratch.push(NUCPaintItem {
                        target: entry.target,
                        records: bytes.as_ptr(),
                        length: bytes.len(),
                    });
                }
                PaintBatchPayload::Owned { offset, len, .. } => {
                    crate::trace::count!(crate::trace::Counter::PaintBuffers);
                    crate::trace::count!(crate::trace::Counter::PaintBytes, *len);
                    let slice = &batch.owned_buf[*offset..*offset + *len];
                    batch.items_scratch.push(NUCPaintItem {
                        target: entry.target,
                        records: slice.as_ptr(),
                        length: slice.len(),
                    });
                }
                PaintBatchPayload::Resized => {
                    batch.items_scratch.push(NUCPaintItem {
                        target: entry.target,
                        records: std::ptr::null(),
                        length: 0,
                    });
                }
            }
        }
    }
    let forgotten_base = ENGINE.with(|e| {
        let mut e = e.borrow_mut();
        e.flushing_batch += 1;
        e.flush_forgotten.len()
    });
    match painter.by_node {
        None => {
            if let Some(cb) = painter.paint_batch {
                // SAFETY: the host registered `cb`; `items_scratch`, `owned_buf`, and every
                // `Rc<[u8]>` in `batch.entries` stay alive and unmutated for the call.
                unsafe { cb(batch.items_scratch.as_ptr(), batch.items_scratch.len()) };
                let forgotten = end_batch_flush(forgotten_base);
                for entry in batch.entries.drain(..) {
                    if !matches!(entry.payload, PaintBatchPayload::Resized)
                        && !was_forgotten(&forgotten, entry.node)
                    {
                        // SAFETY: `entry.node` was live on entry and not destroyed during `cb`.
                        unsafe { node::at(entry.node) }.css.set_painted(true);
                    }
                }
            } else {
                for entry in batch.entries.drain(..) {
                    if is_currently_forgotten(forgotten_base, entry.node) {
                        continue;
                    }
                    match entry.payload {
                        PaintBatchPayload::Shared(_, bytes) => {
                            crate::trace::count!(crate::trace::Counter::PaintBuffers);
                            crate::trace::count!(crate::trace::Counter::PaintBytes, bytes.len());
                            // SAFETY: the caller's contract.
                            unsafe { (painter.paint)(entry.target, bytes.as_ptr(), bytes.len()) };
                            if !is_currently_forgotten(forgotten_base, entry.node) {
                                // SAFETY: `entry.node` is still live.
                                unsafe { node::at(entry.node) }.css.set_painted(true);
                            }
                        }
                        PaintBatchPayload::Owned { offset, len, .. } => {
                            let slice = &batch.owned_buf[offset..offset + len];
                            crate::trace::count!(crate::trace::Counter::PaintBuffers);
                            crate::trace::count!(crate::trace::Counter::PaintBytes, slice.len());
                            // SAFETY: the caller's contract.
                            unsafe { (painter.paint)(entry.target, slice.as_ptr(), slice.len()) };
                            if !is_currently_forgotten(forgotten_base, entry.node) {
                                // SAFETY: `entry.node` is still live.
                                unsafe { node::at(entry.node) }.css.set_painted(true);
                            }
                        }
                        PaintBatchPayload::Resized => {
                            // SAFETY: the caller's contract.
                            unsafe { (painter.resized)(entry.target) };
                        }
                    }
                }
                let _ = end_batch_flush(forgotten_base);
            }
        }
        Some(np) => {
            if let Some(cb) = np.paint_batch {
                let count = batch.items_scratch.len();
                batch.missed_scratch.resize(count, 0);
                // SAFETY: the host registered `cb`; all buffers stay alive and unmutated.
                let missed_count = unsafe {
                    cb(
                        batch.items_scratch.as_ptr(),
                        count,
                        batch.missed_scratch.as_mut_ptr(),
                        count,
                    )
                }
                .min(count);
                let forgotten = end_batch_flush(forgotten_base);
                if missed_count == 0 {
                    for entry in batch.entries.drain(..) {
                        if !matches!(entry.payload, PaintBatchPayload::Resized)
                            && !was_forgotten(&forgotten, entry.node)
                        {
                            // SAFETY: `entry.node` was live on entry and not destroyed during `cb`.
                            unsafe { node::at(entry.node) }.css.set_painted(true);
                        }
                    }
                } else {
                    let mut missed_flags = vec![false; count];
                    for &idx in &batch.missed_scratch[..missed_count] {
                        if let Some(slot) = missed_flags.get_mut(idx as usize) {
                            *slot = true;
                        }
                    }
                    for (i, entry) in batch.entries.drain(..).enumerate() {
                        if was_forgotten(&forgotten, entry.node) {
                            continue;
                        }
                        match entry.payload {
                            PaintBatchPayload::Resized => {}
                            PaintBatchPayload::Shared(list, bytes) => {
                                if missed_flags[i] {
                                    // SAFETY: `entry.node` is still live.
                                    unsafe {
                                        requeue_failed_paint(
                                            entry.node,
                                            PendingPaint::Shared(list, bytes),
                                        );
                                    }
                                } else {
                                    // SAFETY: `entry.node` is still live.
                                    unsafe { node::at(entry.node) }.css.set_painted(true);
                                }
                            }
                            PaintBatchPayload::Owned { records, .. } => {
                                if missed_flags[i] {
                                    // SAFETY: `entry.node` is still live.
                                    unsafe {
                                        requeue_failed_paint(
                                            entry.node,
                                            PendingPaint::Owned(records),
                                        );
                                    }
                                } else {
                                    // SAFETY: `entry.node` is still live.
                                    unsafe { node::at(entry.node) }.css.set_painted(true);
                                }
                            }
                        }
                    }
                }
            } else {
                for entry in batch.entries.drain(..) {
                    if is_currently_forgotten(forgotten_base, entry.node) {
                        continue;
                    }
                    match entry.payload {
                        PaintBatchPayload::Shared(list, bytes) => {
                            crate::trace::count!(crate::trace::Counter::PaintBuffers);
                            crate::trace::count!(crate::trace::Counter::PaintBytes, bytes.len());
                            // SAFETY: the caller's contract.
                            let ok = unsafe { (np.paint)(entry.node, bytes.as_ptr(), bytes.len()) };
                            if !is_currently_forgotten(forgotten_base, entry.node) {
                                if ok {
                                    // SAFETY: `entry.node` is still live.
                                    unsafe { node::at(entry.node) }.css.set_painted(true);
                                } else {
                                    // SAFETY: `entry.node` is still live.
                                    unsafe {
                                        requeue_failed_paint(
                                            entry.node,
                                            PendingPaint::Shared(list, bytes),
                                        );
                                    }
                                }
                            }
                        }
                        PaintBatchPayload::Owned {
                            records,
                            offset,
                            len,
                        } => {
                            let slice = &batch.owned_buf[offset..offset + len];
                            crate::trace::count!(crate::trace::Counter::PaintBuffers);
                            crate::trace::count!(crate::trace::Counter::PaintBytes, slice.len());
                            // SAFETY: the caller's contract.
                            let ok = unsafe { (np.paint)(entry.node, slice.as_ptr(), slice.len()) };
                            if !is_currently_forgotten(forgotten_base, entry.node) {
                                if ok {
                                    // SAFETY: `entry.node` is still live.
                                    unsafe { node::at(entry.node) }.css.set_painted(true);
                                } else {
                                    // SAFETY: `entry.node` is still live.
                                    unsafe {
                                        requeue_failed_paint(
                                            entry.node,
                                            PendingPaint::Owned(records),
                                        );
                                    }
                                }
                            }
                        }
                        PaintBatchPayload::Resized => {
                            // SAFETY: the caller's contract.
                            unsafe { (np.resized)(entry.node) };
                        }
                    }
                }
                let _ = end_batch_flush(forgotten_base);
            }
        }
    }
    batch.clear();
    restore_paint_batch(batch);
}

#[inline]
fn was_forgotten(forgotten: &[*mut Node], n: *mut Node) -> bool {
    !forgotten.is_empty() && forgotten.contains(&n)
}

#[inline]
fn is_currently_forgotten(base: usize, n: *mut Node) -> bool {
    ENGINE.with(|e| {
        let e = e.borrow();
        e.flush_forgotten.len() > base && e.flush_forgotten[base..].contains(&n)
    })
}

fn end_batch_flush(base: usize) -> Vec<*mut Node> {
    ENGINE.with(|e| {
        let mut e = e.borrow_mut();
        e.flushing_batch = e.flushing_batch.saturating_sub(1);
        if e.flushing_batch == 0 {
            std::mem::take(&mut e.flush_forgotten)
        } else if e.flush_forgotten.len() > base {
            e.flush_forgotten[base..].to_vec()
        } else {
            Vec::new()
        }
    })
}

fn restore_paint_batch(batch: PaintBatch) {
    ENGINE.with(|e| {
        let mut e = e.borrow_mut();
        if e.paint_batch.entries.is_empty()
            && batch.entries.capacity() >= e.paint_batch.entries.capacity()
        {
            e.paint_batch = batch;
        }
    });
}

/// After the restyle pass: the queued paint goes out before the layout, so a text measures with
/// its new font.
///
/// # Safety
///
/// As [`deliver`].
unsafe fn deliver_queued() {
    crate::trace::span!(crate::trace::Phase::Deliver);
    let queued = ENGINE.with(|e| std::mem::take(&mut e.borrow_mut().paint_queue));
    if queued.is_empty() {
        return;
    }
    let Some(p) = painter() else {
        for n in queued {
            // SAFETY: the caller's contract.
            if let Some(m) = unsafe { node::at(n) }.css.motion_mut() {
                m.queued = false;
            }
        }
        return;
    };
    if !p.has_batch() {
        for n in queued {
            // SAFETY: the caller's contract; a queued node is live (nodes are forgotten on destroy).
            unsafe {
                if let Some(m) = node::at(n).css.motion_mut() {
                    m.queued = false;
                }
                deliver(n);
            }
        }
        return;
    }
    for n in queued {
        // SAFETY: the caller's contract; a queued node is live (nodes are forgotten on destroy).
        let node = unsafe { node::at(n) };
        if let Some(m) = node.css.motion_mut() {
            m.queued = false;
        }
        if !node.css.has_paint_pending() && !node.css.has_motion() {
            continue;
        }
        let Some(sink) = node.sink else { continue };
        if node.css.has_motion() {
            // Preserve strict `motion(n)` -> `paint(n)` ordering relative to earlier batched paints.
            // SAFETY: as above.
            unsafe {
                flush_paint_batch();
                deliver(n);
            }
            continue;
        }
        let pending = ENGINE.with(|e| e.borrow_mut().paint_pending.remove(&(n as usize)));
        node.css.set_paint_pending(false);
        let Some(pending) = pending else { continue };
        if pending.is_empty() {
            continue;
        }
        push_batch_paint(p, n, sink.context, pending, true);
    }
    // SAFETY: the caller's contract.
    unsafe { flush_paint_batch() };
}

/// Properties whose native rendering does not depend on the view's frame size:
/// `painter.resized(n)` is a no-op when every painted property on a node belongs to this set
/// (and the node has no active motion). Any property outside this set — including `TextAlign`,
/// `ObjectFit`, box/border/background/radius/transform/visibility/direction/text-decoration,
/// and any future property — defaults to calling `painter.resized(n)`.
#[inline]
fn prop_size_independent(p: css_schema::StyleProp) -> bool {
    use css_schema::StyleProp as P;
    matches!(
        p,
        P::Color
            | P::FontSize
            | P::FontWeight
            | P::FontStyle
            | P::FontFamily
            | P::LineHeight
            | P::LetterSpacing
            | P::WordSpacing
            | P::TextTransform
            | P::LineClamp
            | P::OverflowWrap
            | P::WordBreak
            | P::Hyphens
            | P::TextWrapMode
            | P::WhiteSpaceCollapse
            | P::TextWrapStyle
            | P::FontVariantNumeric
            | P::FontVariantCaps
            | P::FontVariantLigatures
            | P::FontVariantPosition
            | P::FontFeatureSettings
            | P::FontVariationSettings
            | P::FontWidth
            | P::FontOpticalSizing
            | P::FontKerning
            | P::TabSize
            | P::Opacity
            | P::AccentColor
            | P::UserSelect
            | P::Cursor
    )
}

/// At the layout delivery of a node whose frame size is `size`: its paint in the box when that is
/// due, its pending paint, and `resized` when a painted view changed size.
///
/// # Safety
///
/// As [`deliver`].
pub(crate) unsafe fn paint_after_layout(n: *mut Node, resized: bool) {
    crate::trace::span!(crate::trace::Phase::PaintAfterLayout);
    // SAFETY: the caller's contract.
    let node = unsafe { node::at(n) };
    let was_painted = node.css.painted();
    let mut direct_paint_held = false;
    let mut batch_queued_paint = false;
    if node.css.paint_input().is_some() && (node.css.paint_box_due() || resized) {
        let restyled = node.css.paint_box_due();
        let (first, input_before, enter) = match node.css.motion_mut() {
            Some(m) => (
                std::mem::take(&mut m.first_box),
                m.input_before.take(),
                m.enter.take(),
            ),
            None => (false, None, None),
        };
        let has_motion = node.css.has_motion();
        crate::motion::settle(&mut node.css);
        node.css.set_paint_box_due(false);
        let geom = geom_of(node);
        let input = node.css.paint_input().cloned();
        if let Some(input) = input {
            let need_bytes = !has_motion
                && node.css.inline_paint().is_empty()
                && !node.css.has_paint_pending()
                && node.css.paint.is_none();
            let (shared_list, shared_bytes) = input.resolve_cached(geom, need_bytes);
            if !has_motion && node.css.inline_paint().is_empty() {
                let unchanged = match &node.css.paint {
                    Some(old) => Rc::ptr_eq(old, &shared_list),
                    None => shared_list.is_empty(),
                };
                if !unchanged {
                    if !node.css.has_paint_pending() && node.css.paint.is_none() {
                        let shared_bytes = shared_bytes.expect("encoded for first-paint fast path");
                        // First-paint direct fast path: deliver pre-encoded bytes without
                        // touching `paint_pending`, sorting, or re-encoding.
                        node.css.paint = Some(Rc::clone(&shared_list));
                        if let (Some(painter), Some(sink)) = (painter(), node.sink) {
                            if painter.has_batch() {
                                push_batch_paint(
                                    painter,
                                    n,
                                    sink.context,
                                    PendingPaint::Shared(shared_list, shared_bytes),
                                    false,
                                );
                                batch_queued_paint = true;
                            } else if unsafe { painter.paint(n, sink.context, &shared_bytes) } {
                                // SAFETY: the caller's contract.
                                unsafe { node::at(n) }.css.set_painted(true);
                            } else {
                                direct_paint_held = true;
                                // SAFETY: as above.
                                unsafe {
                                    requeue_failed_paint(
                                        n,
                                        PendingPaint::Shared(shared_list, shared_bytes),
                                    )
                                };
                            }
                        } else {
                            ENGINE.with(|e| {
                                e.borrow_mut().paint_pending.insert(
                                    n as usize,
                                    PendingPaint::Shared(shared_list, shared_bytes),
                                );
                            });
                            node.css.set_paint_pending(true);
                        }
                    } else {
                        let changes = css_paint::diff(node.css.paint_slice(), &shared_list);
                        node.css.paint =
                            (!shared_list.is_empty()).then(|| Rc::clone(&shared_list));
                        if !changes.is_empty() {
                            if !node.css.has_paint_pending()
                                && let (Some(painter), Some(sink)) = (painter(), node.sink)
                            {
                                if painter.has_batch() {
                                    push_batch_paint(
                                        painter,
                                        n,
                                        sink.context,
                                        PendingPaint::Owned(changes),
                                        false,
                                    );
                                    batch_queued_paint = true;
                                } else if unsafe {
                                    encode_and_paint(painter, n, sink.context, &changes)
                                } {
                                    // SAFETY: the caller's contract.
                                    unsafe { node::at(n) }.css.set_painted(true);
                                } else {
                                    direct_paint_held = true;
                                    // SAFETY: as above.
                                    unsafe {
                                        requeue_failed_paint(n, PendingPaint::Owned(changes))
                                    };
                                }
                            } else {
                                add_paint_pending(n, &mut node.css, changes);
                            }
                        }
                    }
                }
            } else {
                let mut list = (*shared_list).clone();
                without_inline(&mut list, node.css.inline_paint());
                let changes = css_paint::diff(node.css.paint_slice(), &list);
                // A style change (not a new size alone) of a node with motion: its transitions.
                let now = if let (true, true, Some(enter)) = (restyled, first, &enter) {
                    // It starts being rendered: its transitions from its `@starting-style` values,
                    // computed in its box as its own are.
                    ENGINE.with(|e| {
                        let mut e = e.borrow_mut();
                        let e = &mut *e;
                        if !e.motion.active() {
                            return changes.clone();
                        }
                        let images = e
                            .sheet
                            .as_ref()
                            .map_or(&[][..], |s| &s.stylesheet().images[..]);
                        let paint = css_paint::Paint { geom, images };
                        let env = css_paint::PaintEnv {
                            lens: enter.input.lens,
                        };
                        let mut start = css_paint::compute_in_box(
                            enter.input.kind,
                            &enter.input.decls,
                            &enter.input.parent,
                            &env,
                            &paint,
                        )
                        .0;
                        without_inline(&mut start, node.css.inline_paint());
                        let declared = node.css.motion().and_then(|m| m.declared.clone());
                        let extra = crate::motion::entered(
                            &mut e.motion,
                            &mut node.css,
                            declared.as_ref(),
                            &start,
                            &list,
                        );
                        let mut all = changes.clone();
                        for (p, v) in extra {
                            if !all.iter().any(|(q, _)| *q == p) {
                                all.push((p, v));
                            }
                        }
                        all
                    })
                } else if restyled && !first && has_motion {
                    // A used value that follows the box (a radius in percent) changes with the size
                    // while its computed value stays: only a style whose computed value the style
                    // change could have changed transitions (CSS Transitions 1 §3).
                    let (moved, mut plain): (PaintList, PaintList) = match &input_before {
                        Some(old) if old.context_eq(&input) => changes
                            .iter()
                            .cloned()
                            .partition(|(p, _)| old.declared(*p) != input.declared(*p)),
                        _ => (changes.clone(), PaintList::new()),
                    };
                    ENGINE.with(|e| {
                        let mut e = e.borrow_mut();
                        if !e.motion.active() {
                            return changes.clone();
                        }
                        let before = node.css.paint.take();
                        let declared = node.css.motion().and_then(|m| m.declared.clone());
                        let mut now = crate::motion::style_changed(
                            &mut e.motion,
                            &mut node.css,
                            n,
                            declared.as_ref(),
                            before.as_deref().map_or(&[][..], Vec::as_slice),
                            moved,
                            true,
                        );
                        node.css.paint = before;
                        now.append(&mut plain);
                        now
                    })
                } else {
                    changes.clone()
                };
                fold(&mut node.css.paint, &changes);
                add_paint_pending(n, &mut node.css, now);
            }
        }
    }
    // Re-read after direct paint delivery in case a host callback touched the node.
    // SAFETY: the caller's contract.
    let node = unsafe { node::at(n) };
    // Key frames that follow the box (a percentage of it) are computed with it, after its own
    // paint in the box: a key frame may add to the node's own value (`animation-composition`).
    if crate::motion::animations_at_delivery(&node.css, resized) {
        let geom = geom_of(node);
        ENGINE.with(|e| {
            let mut e = e.borrow_mut();
            let e = &mut *e;
            let images = e
                .sheet
                .as_ref()
                .map_or(&[][..], |s| &s.stylesheet().images[..]);
            let paint = css_paint::Paint { geom, images };
            crate::motion::build_animations(&mut e.motion, &mut node.css, Some(&paint));
        });
    }
    if (!direct_paint_held && node.css.has_paint_pending()) || node.css.has_motion() {
        if node.css.has_motion() {
            // Preserve strict ordering before motion delivery.
            // SAFETY: the caller's contract.
            unsafe {
                flush_paint_batch();
                deliver(n);
            }
        } else if let (Some(painter), Some(sink)) = (painter(), node.sink)
            && painter.has_batch()
        {
            let pending = ENGINE.with(|e| e.borrow_mut().paint_pending.remove(&(n as usize)));
            node.css.set_paint_pending(false);
            if let Some(pending) = pending
                && !pending.is_empty()
            {
                push_batch_paint(painter, n, sink.context, pending, true);
                batch_queued_paint = true;
            }
        } else {
            // SAFETY: the caller's contract.
            unsafe { deliver(n) };
        }
    }
    // SAFETY: as above (re-read after `deliver` in case host callback touched the node).
    let node = unsafe { node::at(n) };
    let has_motion = node.css.has_motion();
    let will_be_painted = node.css.painted() || batch_queued_paint;
    let delivered_first_paint = !was_painted && will_be_painted;
    let skip_first_paint_resize = delivered_first_paint && !has_motion;
    if resized
        && will_be_painted
        && !skip_first_paint_resize
        && (has_motion
            || !node
                .css
                .paint_slice()
                .iter()
                .all(|(p, _)| prop_size_independent(*p)))
        && let (Some(painter), Some(sink)) = (painter(), node.sink)
    {
        if painter.has_batch() && !has_motion {
            push_batch_resized(painter, n, sink.context);
        } else {
            // SAFETY: the caller's contract; `sink.context` is the node's owner.
            unsafe { painter.resized(n, sink.context) };
        }
    }
}

/// A node's boxes after layout, as painting takes them. The size is the frame the view was given,
/// snapped to the host's grid: what is painted in the box (a background's tiles, a gradient's line,
/// the radii) fills the view to its last pixel. The layout's own size can be a fraction of a pixel
/// off it (a third of a row of 320px is 106.67, snapped to whole points 107 on iOS), which left the
/// next tile's start in the last pixel.
fn geom_of(node: &Node) -> css_paint::Geom {
    let l = &node.layout;
    css_paint::Geom {
        size: (node.frame.width, node.frame.height),
        border: [l.border.top, l.border.right, l.border.bottom, l.border.left],
        padding: [
            l.padding.top,
            l.padding.right,
            l.padding.bottom,
            l.padding.left,
        ],
        margin: [l.margin.top, l.margin.right, l.margin.bottom, l.margin.left],
        clips: !matches!(node.styled().overflow().x, taffy::Overflow::Visible)
            || !matches!(node.styled().overflow().y, taffy::Overflow::Visible),
        scale: node.scale,
    }
}

/// A measured node's view marked it dirty (`NLMarkDirty`). NitroUI's label does that after
/// building its text from its props, which drops the CSS text styles laid over it: a painted
/// text is queued to get them back at the next solve, before it is measured.
///
/// # Safety
///
/// `n` is live, on this thread.
pub(crate) unsafe fn text_dirtied(n: *mut Node) {
    // SAFETY: the caller's contract.
    let node = unsafe { node::at(n) };
    // (A text with runs has them laid over its text also when nothing else of it is styled.)
    if !node.has_measure() || (node.css.paint_is_empty() && !node.css.has_runs()) {
        return;
    }
    ENGINE.with(|e| {
        let mut e = e.borrow_mut();
        if !e.text_queue.contains(&n) {
            e.text_queue.push(n);
        }
    });
}

/// The fonts a family name resolves to changed on the host: a face of the stylesheet's
/// `@font-face` rules was registered after texts were styled (a hot update, a stylesheet reached
/// only through `import()`), or its file was replaced. Every painted text of a laid-out tree gets
/// its CSS text styles again (`text_changed`), is measured again, and the roots are laid out.
/// Nothing when no painted text is laid out: fonts registered before the first render cost nothing.
///
/// # Safety
///
/// As [`relayout`].
pub(crate) unsafe fn fonts_changed() {
    crate::ffi::drain_destroys();
    let roots = ENGINE.with(|e| e.borrow().roots.clone());
    let mut any = false;
    let mut stack: Vec<*mut Node> = Vec::new();
    for (root, _, _) in roots {
        stack.push(root as *mut Node);
        while let Some(n) = stack.pop() {
            // SAFETY: the caller's contract: a remembered root and what is below it are live.
            let node = unsafe { node::at(n) };
            stack.extend(node.children.iter().copied());
            if node.has_measure() && !node.css.paint_is_empty() {
                // SAFETY: as above.
                unsafe {
                    node::mark_dirty(n);
                    text_dirtied(n);
                }
                any = true;
            }
        }
    }
    if any {
        // SAFETY: the caller's contract.
        unsafe { relayout() };
    }
}

/// At a solve, after the restyle pass: the queued texts get their CSS text styles back.
///
/// # Safety
///
/// As [`deliver`].
pub(crate) unsafe fn refresh_texts() {
    crate::trace::span!(crate::trace::Phase::Texts);
    let Some(painter) = painter() else { return };
    let queued = ENGINE.with(|e| std::mem::take(&mut e.borrow_mut().text_queue));
    for n in queued {
        // SAFETY: the caller's contract; a queued node is live (nodes are forgotten on destroy).
        let node = unsafe { node::at(n) };
        if let Some(sink) = node.sink {
            // SAFETY: the caller's contract; `sink.context` is the node's owner.
            unsafe { painter.text_changed(n, sink.context) };
        }
    }
}

fn or_bloom(a: [u64; 4], b: [u64; 4]) -> [u64; 4] {
    [a[0] | b[0], a[1] | b[1], a[2] | b[2], a[3] | b[3]]
}

#[inline]
fn own_bloom_in(kind_blooms: &[[u64; 4]], css: &node::CssNode) -> [u64; 4] {
    if css.anonymous() {
        return [0; 4];
    }
    let base = kind_blooms[css.kind_id as usize];
    match css.attr_bloom() {
        Some(bloom) => or_bloom(base, bloom),
        None => base,
    }
}

/// After a node's element or classes changed: updates its `kind_id` (and its attribute bloom if
/// any attributes are present).
///
/// # Safety
///
/// `n` is live, on this thread.
pub(crate) unsafe fn kind_changed(n: *mut Node) {
    // SAFETY: the caller's contract.
    let css = &mut unsafe { node::at(n) }.css;
    let component = css.element.unwrap_or(NO_ELEMENT);
    let class_idx = css.class_list.index();
    let kind_id = ENGINE.with(|e| {
        let mut e = e.borrow_mut();
        let e = &mut *e;
        if let Some(cached) = e.classes.cached_kind(class_idx, component) {
            return cached;
        }
        let classes = e.classes.get_by_index(class_idx);
        let mut sorted: Vec<&str> = classes.iter().map(String::as_str).collect();
        sorted.sort_unstable();
        sorted.dedup();
        let h = kind_hash(component, &sorted);
        let id = {
            let bucket = e.kinds.entry(h).or_default();
            if let Some((_, _, id)) = bucket.iter().find(|(c, k, _)| {
                *c == component && k.iter().map(String::as_str).eq(sorted.iter().copied())
            }) {
                *id
            } else {
                let id = e.kind_count;
                e.kind_count = e.kind_count.saturating_add(1);
                e.kind_blooms.push(css_match::own_bloom(component, classes));
                bucket.push((
                    component,
                    sorted.iter().map(|c| (*c).to_owned()).collect(),
                    id,
                ));
                id
            }
        };
        e.classes.cache_kind(class_idx, component, id);
        id
    });
    css.kind_id = kind_id;
    if !css.attrs().is_empty() {
        refresh_attr_bloom(css);
    }
}

/// Updates the attribute bloom bits kept in `RareCss`.
pub(crate) fn refresh_attr_bloom(css: &mut node::CssNode) {
    let component = css.element.unwrap_or(NO_ELEMENT);
    if let Some(rare) = css.rare.as_deref_mut() {
        rare.attr_bloom = if rare.attrs.is_empty() {
            [0; 4]
        } else {
            css_match::own_bloom_with(component, &[], &rare.attrs)
        };
    }
}

/// A kind's hash: its element and its sorted classes.
fn kind_hash(component: ComponentId, sorted: &[&str]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = FxHasher::default();
    component.hash(&mut h);
    for c in sorted {
        h.write(c.as_bytes());
        h.write_u8(0xff);
    }
    h.finish()
}


/// A kind of node and its number: its element, its sorted classes.
type Kind = (ComponentId, Vec<String>, u32);

// ---------------------------------------------------------------------------------------------
// Query containers (CSS Contain 3): `@container`, `cq*` units, size containment.

/// Whether `@container` condition `c` holds for node `n`: each of its queries against the
/// query's container ([`find_container`]): its content box of the last layout, its font size,
/// its own containers' boxes for `cq*` (`sized`: some node is a size container), and for a
/// `style()` query its custom properties.
///
/// # Safety
///
/// `n` and its ancestors are live, on this thread; the ancestors were styled in this pass.
unsafe fn container_condition_holds(
    sheet: &Sheet,
    c: u16,
    n: *mut Node,
    env: &css_match::Env,
    sized: bool,
) -> bool {
    let Some(cond) = sheet.stylesheet().containers.get(usize::from(c)) else {
        return false;
    };
    cond.queries.iter().all(|q| {
        // SAFETY: the caller's contract.
        let Some(p) = (unsafe { find_container(n, q) }) else {
            return false;
        };
        // SAFETY: as above.
        let a = unsafe { node::at(p) };
        let plain = css_match::ContainerFacts {
            size: a.css.container_box(),
            env,
            font_size: a.css.em,
            // SAFETY: as above, for the container and its ancestors.
            container_units: if sized {
                unsafe { container_units(p) }
            } else {
                (None, None)
            },
            style: None,
        };
        if !css_match::query_reads_style(&q.condition) {
            return css_match::container_query_holds(&q.condition, &plain);
        }
        let registered = &sheet.stylesheet().properties;
        let len = |l: css_schema::Length| plain.len(l);
        // `light-dark()` in the query's value is picked by the container's used scheme.
        let dark = a
            .css
            .paint_inherited
            .as_deref()
            .map_or(env.dark, |p| css_paint::used_dark(&[], p, env.dark));
        let style = |name: &str, value: Option<&[css_schema::Component]>| {
            css_vars::style_query_holds(&a.css.vars, name, value, registered, dark, &len)
        };
        css_match::container_query_holds(
            &q.condition,
            &css_match::ContainerFacts {
                style: Some(&style),
                ..plain
            },
        )
    })
}

/// The query container of a query of node `n` (CSS Contain 3 §2.1): its nearest ancestor with
/// the query's name, if it has one, and a `container-type` that fits the size features it
/// reads (`size` for a height, `inline-size` or `size` for a width alone). A query that reads
/// no size (only `style()`) takes any element: every element is a style container. A scroll
/// view's anonymous content node is not an element.
///
/// # Safety
///
/// `n` and its ancestors are live, on this thread.
unsafe fn find_container(n: *mut Node, q: &css_schema::ContainerQuery) -> Option<*mut Node> {
    use css_schema::ContainerType as C;
    let (reads_width, reads_height) = css_match::query_reads_size(&q.condition);
    // SAFETY: the caller's contract.
    let mut p = unsafe { node::at(n) }.layout_parent();
    while !p.is_null() {
        // SAFETY: as above.
        let a = unsafe { node::at(p) };
        let fits = match a.css.container() {
            _ if !reads_width && !reads_height => !a.css.anonymous(),
            C::Size => true,
            C::InlineSize => !reads_height,
            _ => false,
        };
        let named = q
            .name
            .as_ref()
            .is_none_or(|name| a.css.container_names().iter().any(|x| x == name));
        if fits && named {
            return Some(p);
        }
        p = a.layout_parent();
    }
    None
}

/// What `cq*` units of node `n` are of: the width of its nearest `inline-size` or `size`
/// container, the height of its nearest `size` container (CSS Contain 3 §6); `None` for an axis
/// without one, or before the container's first layout (the small viewport stands in).
///
/// # Safety
///
/// As [`find_container`].
unsafe fn container_units(n: *mut Node) -> (Option<f32>, Option<f32>) {
    use css_schema::ContainerType as C;
    let (mut w, mut h) = (None, None);
    let (mut found_w, mut found_h) = (false, false);
    // SAFETY: the caller's contract.
    let mut p = unsafe { node::at(n) }.layout_parent();
    while !p.is_null() && !(found_w && found_h) {
        // SAFETY: as above.
        let a = unsafe { node::at(p) };
        let b = a.css.container_box();
        let ct = a.css.container();
        if !found_w && matches!(ct, C::Size | C::InlineSize) {
            (w, found_w) = (b.map(|b| b.0), true);
        }
        if !found_h && ct == C::Size {
            (h, found_h) = (b.map(|b| b.1), true);
        }
        p = a.layout_parent();
    }
    (w, h)
}

/// A node's computed `container-type` and `container-name` from its declarations (`inherit`:
/// its parent's; neither inherits otherwise).
fn container_of(
    decls: &[Decl],
    wide: &[(css_schema::StyleProp, css_schema::CssWide)],
    node: &Node,
) -> (css_schema::ContainerType, Vec<String>) {
    use css_schema::{CssWide, StyleProp as P};
    let mut kind = css_schema::ContainerType::Normal;
    let mut names = Vec::new();
    for d in decls {
        match d {
            Decl::ContainerType(t) => kind = *t,
            Decl::ContainerName(v) => names.clone_from(v),
            _ => {}
        }
    }
    let p = node.layout_parent();
    if !p.is_null() {
        // SAFETY: a node's parent is live while it is, styled before it.
        let parent = unsafe { &*p };
        for (prop, k) in wide {
            match (prop, k) {
                (P::ContainerType, CssWide::Inherit) => kind = parent.css.container(),
                (P::ContainerName, CssWide::Inherit) => {
                    names.clear();
                    names.extend_from_slice(parent.css.container_names());
                }
                _ => {}
            }
        }
    }
    (kind, names)
}

/// Gives a node its container type and names from its cascade, and whether its style read a
/// container. A new type changes its size containment (a new layout) and, with new names, what
/// its descendants' queries find (they are styled again).
///
/// # Safety
///
/// As [`restyle`].
unsafe fn take_container(e: &mut Engine, n: *mut Node, cascaded: &Cascaded, conditions: bool) {
    // SAFETY: the caller's contract.
    let node = unsafe { node::at(n) };
    node.css.set_reads_containers(conditions || cascaded.reads_units);
    let kind_changed = node.css.container() != cascaded.container;
    if !kind_changed && node.css.container_names() == cascaded.container_names.as_slice() {
        return;
    }
    node.css.set_container(cascaded.container);
    node.css.set_container_names(&cascaded.container_names);
    if cascaded.container != css_schema::ContainerType::Normal && !e.containers.contains(&n) {
        e.containers.push(n);
    }
    // SAFETY: as above.
    unsafe {
        if kind_changed {
            node::mark_dirty(n);
        }
        mark_container_readers(n);
    }
}

/// Marks the descendants of `n` whose style read a container for restyle. Whether it marked
/// any.
///
/// # Safety
///
/// As [`mark`], for `n` and its descendants.
unsafe fn mark_container_readers(n: *mut Node) -> bool {
    let mut any = false;
    let mut i = 0;
    // SAFETY: the caller's contract.
    while let Some(&c) = unsafe { node::at(n) }.children.get(i) {
        // SAFETY: as above.
        unsafe {
            if node::at(c).css.reads_containers() {
                mark(c, false);
                any = true;
            }
            any |= mark_container_readers(c);
        }
        i += 1;
    }
    any
}

/// After a layout of `root`: each container in it whose content box changed takes the new box,
/// and the descendants whose style read a container are marked for restyle. Whether any was:
/// the caller styles and lays out once more (CSS Contain 3 §2: style and layout interleave; a
/// second change waits for the next layout, the loop guard browsers have).
///
/// # Safety
///
/// `root` and every node below it are live, on this thread, laid out.
pub(crate) unsafe fn containers_moved(root: *mut Node) -> bool {
    crate::trace::span!(crate::trace::Phase::Containers);
    let containers = ENGINE.with(|e| e.borrow().containers.clone());
    let mut any = false;
    for c in containers {
        // SAFETY: a registered container is live (forgotten when destroyed).
        let node = unsafe { node::at(c) };
        if node.css.container() == css_schema::ContainerType::Normal {
            continue;
        }
        // In this tree only.
        let mut top = c;
        // SAFETY: as above.
        unsafe {
            while !node::at(top).parent.is_null() {
                top = node::at(top).parent;
            }
        }
        if top != root {
            continue;
        }
        let content = css_layout::container_content_box(&node.layout);
        let same = node
            .css
            .container_box()
            .is_some_and(|prev| css_layout::container_box_eq(prev, content));
        if same {
            continue;
        }
        node.css.set_container_box(Some(content));
        // SAFETY: as above.
        any |= unsafe { mark_container_readers(c) };
        ENGINE.with(|e| {
            let mut e = e.borrow_mut();
            if !e.watchers.is_empty() {
                e.watchers.mark_all_dirty();
            }
        });
    }
    any
}

/// The engine's current style generation.
pub(crate) fn generation() -> u64 {
    ENGINE.with(|e| e.borrow().generation)
}

/// What lengths on node `n` resolve against: its own `em`, `rem`, viewport, and container units.
///
/// # Safety
///
/// `n` and its ancestors are live, on this thread.
pub(crate) unsafe fn node_lens(n: *mut Node) -> Lens {
    // SAFETY: the caller's contract.
    let em = unsafe { node::at(n) }.css.em;
    let cq = ENGINE.with(|e| !e.borrow().containers.is_empty());
    let container = if cq {
        // SAFETY: the caller's contract.
        unsafe { container_units(n) }
    } else {
        (None, None)
    };
    ENGINE.with(|e| {
        let e = e.borrow();
        let rf = if e.doc_root == Some(n as usize) {
            e.rf()
        } else {
            e.rem()
        };
        let em = if em > 0.0 { em } else { rf };
        let mut lens = Lens::new(rf, &e.units).with_em(em);
        lens.viewport.container = container;
        lens
    })
}

/// A stylesheet is loaded.
pub(crate) fn has_stylesheet() -> bool {
    ENGINE.with(|e| e.borrow().sheet.is_some())
}

/// The preferred color scheme (`prefers-color-scheme`).
pub(crate) fn dark() -> bool {
    ENGINE.with(|e| e.borrow().media.dark)
}

/// The window as `@media` and the units read it: size, root font size, safe area. What the values
/// JS reads may depend on beyond a restyle (a variable in `vw`, read as a length).
pub(crate) fn window_key() -> [f32; 7] {
    ENGINE.with(|e| {
        let m = &e.borrow().media;
        let s = m.safe_area;
        [m.width, m.height, m.root_font_size, s.top, s.right, s.bottom, s.left]
    })
}

/// `prefers-contrast` as the engine has it.
pub(crate) fn contrast() -> css_schema::Contrast {
    ENGINE.with(|e| e.borrow().media.contrast)
}

#[cfg(test)]
mod fx_hasher_tests {
    use std::hash::BuildHasher;

    /// css-match's FxHasher, which the engine's maps use too: node addresses a node's size apart
    /// spread over a table's low bits (32 of 1024 buckets without the rotation at `finish`).
    #[test]
    fn aligned_keys_spread() {
        let build = css_match::FxBuild::default();
        let stride = std::mem::size_of::<crate::node::Node>();
        let low: std::collections::HashSet<u64> = (0..1024usize)
            .map(|i| build.hash_one(0x1_0000_0000usize + i * stride) & 1023)
            .collect();
        assert!(low.len() > 256, "{} distinct buckets of 1024", low.len());
    }

    #[test]
    fn cascade_scratch_reuses_reference_capacity() {
        let values = [1u32, 2, 3, 4];
        let mut refs: Vec<&u32> = Vec::with_capacity(8);
        refs.extend(values.iter());
        let cap = refs.capacity();
        let ptr = refs.as_ptr();
        let stored: Vec<&'static u32> = super::reuse_refs(refs);
        assert!(stored.is_empty());
        assert_eq!(stored.capacity(), cap);
        assert_eq!(stored.as_ptr(), ptr);
        let back: Vec<&u32> = super::reuse_refs(stored);
        assert!(back.is_empty());
        assert_eq!(back.capacity(), cap);
        assert_eq!(back.as_ptr(), ptr);
    }
}
