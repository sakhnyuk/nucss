//! The values JS reads (docs/JS-VALUES.md): custom properties of the document root or any live
//! node, typed — a color, a number or a length, or the text — plus per-node change subscriptions.
//!
//! The document root is the web's `document.documentElement` as `getComputedStyle` sees it: a
//! node of the engine's own (`Engine::doc_root`), in no tree, styled by the same code as every
//! node (`css::restyle`), never painted or animated. Any live node is evaluated with its own
//! `em`, `rem`, `color-scheme`, `currentcolor`, and query container units.

use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::ffi::c_char;
use std::rc::Rc;

use css_match::FxBuild;
use css_schema::{Component, Style, StyleProp};
use css_vars::Vars;

use crate::css::{self, ENGINE};
use crate::node::{self, CssNode, Node};

/// The host's color resolver (`nuc_set_color_resolver`): a `css-paint` color value on the wire,
/// the scheme it is resolved in, `0xRRGGBBAA` out.
pub(crate) type ColorResolver = unsafe extern "C" fn(*const u8, usize, bool) -> u32;

/// The JS callback notified when a watched node's custom property changes (`gone = false`) or
/// when a watched node is destroyed (`gone = true`, `name` empty).
pub(crate) type NodeValuesListener = unsafe extern "C" fn(*mut Node, *const c_char, usize, bool);

thread_local! {
    static RESOLVER: Cell<Option<ColorResolver>> = const { Cell::new(None) };
    static LISTENER: Cell<Option<unsafe extern "C" fn()>> = const { Cell::new(None) };
    static NODE_LISTENER: Cell<Option<NodeValuesListener>> = const { Cell::new(None) };
    static FLUSHING: Cell<bool> = const { Cell::new(false) };
}

/// Per-node custom property watchers stored on [`css::Engine`].
#[derive(Default)]
pub(crate) struct NodeWatchers {
    by_node: HashMap<usize, Vec<WatchedVar>, FxBuild>,
    dirty: HashSet<usize, FxBuild>,
    dead: Vec<usize>,
}

struct WatchedVar {
    name: String,
    last: Option<Value>,
}

impl NodeWatchers {
    pub(crate) fn is_empty(&self) -> bool {
        self.by_node.is_empty() && self.dead.is_empty()
    }

    pub(crate) fn watched_nodes(&self) -> usize {
        self.by_node.len()
    }

    pub(crate) fn dirty_len(&self) -> usize {
        self.dirty.len()
    }

    pub(crate) fn dirty_is_empty(&self) -> bool {
        self.dirty.is_empty()
    }

    pub(crate) fn dead_is_empty(&self) -> bool {
        self.dead.is_empty()
    }

    pub(crate) fn mark_dirty(&mut self, n: *mut Node) {
        self.dirty.insert(n as usize);
    }

    pub(crate) fn mark_all_dirty(&mut self) {
        self.dirty.extend(self.by_node.keys().copied());
    }

    /// Called from `css::forget(n)` when a node with `WATCHED_VARS` is destroyed.
    pub(crate) fn forget(&mut self, n: *mut Node) {
        let key = n as usize;
        if self.by_node.remove(&key).is_some() {
            self.dead.push(key);
        }
        self.dirty.remove(&key);
    }
}

pub(crate) fn set_color_resolver(r: Option<ColorResolver>) {
    RESOLVER.with(|c| c.set(r));
}

/// A root or per-node listener is active: only then does `nuc_set_window` check window keys.
pub(crate) fn listening() -> bool {
    LISTENER.with(|c| c.get().is_some())
        || ENGINE.with(|e| !e.borrow().watchers.is_empty())
}

pub(crate) fn set_listener(l: Option<unsafe extern "C" fn()>) {
    LISTENER.with(|c| c.set(l));
}

pub(crate) fn set_node_listener(l: Option<NodeValuesListener>) {
    NODE_LISTENER.with(|c| c.set(l));
}

/// Tells JS that the values may have changed: called by the engine's functions after the
/// stylesheet, the environment or the host's traits changed, outside any layout and with no
/// engine borrow held.
pub(crate) fn changed() {
    crate::ffi::drain_destroys();
    if let Some(l) = LISTENER.with(Cell::get) {
        // SAFETY: the listener's contract: callable on this thread.
        unsafe { l() };
    }
    let has_watchers = ENGINE.with(|e| {
        let mut e = e.borrow_mut();
        if e.watchers.is_empty() {
            return false;
        }
        e.watchers.mark_all_dirty();
        true
    });
    if has_watchers {
        // SAFETY: on the UI thread, outside a layout, no engine borrow held.
        unsafe { flush_watchers() };
    }
}

/// The document root, styled for the current stylesheet, environment and JS variables; `None`
/// before a stylesheet is loaded.
///
/// # Safety
///
/// On the UI thread, outside a layout, with no engine borrow held.
pub(crate) unsafe fn doc_root() -> Option<*mut Node> {
    if !css::has_stylesheet() {
        return None;
    }
    let n = css::document_root();
    // SAFETY: the caller's contract; the node is the engine's and in no tree.
    unsafe { css::restyle(n) };
    Some(n)
}

/// Ensures `n`, its ancestors, and the document root are styled for the current generation and
/// have no pending restyle flags. Returns `false` if no stylesheet is loaded or `n` is in a
/// detached subtree (neither `doc_root` nor under a solved root), avoiding restyling detached
/// subtrees and starting spurious transitions. O(1) fast-path when already up to date.
///
/// # Safety
///
/// `n` is live, on this thread, outside a layout, with no engine borrow held.
unsafe fn ensure_styled(n: *mut Node) -> bool {
    if !css::has_stylesheet() {
        return false;
    }
    let generation = css::generation();
    let doc = css::document_root();
    let mut needs = {
        // SAFETY: `doc` is the engine's own live node.
        let d = &unsafe { node::at(doc) }.css;
        d.generation != generation || d.restyle || d.subtree || d.below
    };
    let mut top = n;
    loop {
        if crate::ffi::is_pending_destroy(top) {
            return false;
        }
        // SAFETY: the caller's contract (`top` is live and not pending destroy).
        let node = unsafe { node::at(top) };
        if node.css.generation != generation || node.css.restyle || node.css.subtree || node.css.below {
            needs = true;
        }
        if node.parent.is_null() {
            break;
        }
        top = node.parent;
    }
    if top != doc && !css::is_root(top) {
        return false;
    }
    if needs {
        // SAFETY: `top` is `doc` or a live solved root on this thread.
        unsafe { css::restyle(top) };
    }
    true
}

/// `var(name)` as the value of `prop`, built by the value grammar from `vars` in scheme `dark`.
fn built_from(vars: &Vars, name: &str, prop: StyleProp, dark: bool) -> Option<Style> {
    vars.get(name)?;
    let pending = [Style::Pending {
        prop,
        from: prop.name().unwrap_or_default().to_owned(),
        value: vec![Component::Function(
            "var".into(),
            vec![vec![Component::Ident(name.to_owned())]],
        )],
    }];
    let resolved = css_vars::resolve(&pending, vars, dark);
    resolved.decls.last().cloned()
}

/// A variable's value as JS gets it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Value {
    /// A color, `0xRRGGBBAA` sRGB.
    Color(u32),
    /// A `<number>`, or a `<length>` in points.
    Number(f32),
    /// Anything else: the computed value as CSS text.
    Text(String),
}

/// The custom property `name` on any live node `n`, typed: a color (in `n`'s used color scheme
/// with `n`'s `currentcolor`), then a number or a length in points (with `n`'s own `em`, `rem`,
/// viewport and container units), else its CSS text. `None`: `n` is null/destroyed, no stylesheet
/// is loaded, or `name` has no value on `n`.
///
/// # Safety
///
/// `n` is null or a live node on this thread (or queued in `PENDING` from another thread), outside
/// a layout, with no engine borrow held.
pub(crate) unsafe fn value_of(n: *mut Node, name: &str) -> Option<Value> {
    if n.is_null() || !css::has_stylesheet() {
        return None;
    }
    let dead = if FLUSHING.with(Cell::get) {
        crate::ffi::is_pending_destroy(n)
    } else {
        // Outside `flush_watchers` and outside any layout, draining deferred off-thread
        // destroys before `ensure_styled` -> `css::restyle` keeps the host callback contract intact.
        crate::ffi::drain_destroys().contains(&(n as usize))
    };
    if dead {
        return None;
    }
    // SAFETY: the caller's contract (`n` is live and not pending destroy).
    if !unsafe { ensure_styled(n) } {
        return None;
    }
    // SAFETY: as above.
    let node = unsafe { node::at(n) };
    let tokens: Rc<[Component]> = Rc::from(node.css.vars.get(name)?);
    let vars = node.css.vars.clone();
    let preferred = css::dark();
    let dark = node
        .css
        .paint_inherited
        .as_deref()
        .map_or(preferred, |p| css_paint::used_dark(&[], p, preferred));
    let current_color = node
        .css
        .paint_inherited
        .as_deref()
        .map(|p| p.color().clone())
        .unwrap_or(css_paint::ROOT_COLOR);

    if let Some(Style::Color(c)) = built_from(&vars, name, StyleProp::Color, dark) {
        let v = css_paint::color_value(&c, &current_color);
        if let Some([r, g, b, a]) = css_paint::srgb8_of(&v) {
            return Some(Value::Color(u32::from_be_bytes([r, g, b, a])));
        }
        if let Some(resolve) = RESOLVER.with(Cell::get) {
            let mut bytes = Vec::new();
            css_paint::write_style_value(&mut bytes, &v);
            // SAFETY: the resolver's contract: it reads `bytes` during the call.
            return Some(Value::Color(unsafe { resolve(bytes.as_ptr(), bytes.len(), dark) }));
        }
    }

    if let [Component::Number(v)] = &tokens[..] {
        return Some(Value::Number(*v));
    }
    if let Some(built) = built_from(&vars, name, StyleProp::Width, dark) {
        // SAFETY: the caller's contract.
        let lens = unsafe { css::node_lens(n) };
        let v = match built {
            Style::Width(css_schema::Dimension::Length(l)) => css_values::len(l, &lens),
            Style::Calc(StyleProp::Width, c) => css_values::calc_at(&c, &lens, f32::NAN),
            _ => f32::NAN,
        };
        if v.is_finite() {
            return Some(Value::Number(v));
        }
    }

    Some(Value::Text(Component::css_text(&tokens)))
}

/// The custom property `name` at the document root, typed: a color, then a number or a length,
/// else its text. `None`: it has no value (or no stylesheet is loaded).
///
/// # Safety
///
/// As [`doc_root`].
pub(crate) unsafe fn value(name: &str) -> Option<Value> {
    if !css::has_stylesheet() {
        return None;
    }
    let n = css::document_root();
    // SAFETY: `n` is the engine's own live document root.
    unsafe { value_of(n, name) }
}

/// Subscribes to changes of the custom property `name` on node `n`, recording its current value
/// so the listener is notified only when the computed value actually changes.
///
/// # Safety
///
/// `n` is null or a live node on this thread (or queued in `PENDING` from another thread), outside
/// a layout, with no engine borrow held.
pub(crate) unsafe fn watch(n: *mut Node, name: &str) {
    if n.is_null() || name.is_empty() {
        return;
    }
    if crate::ffi::drain_destroys().contains(&(n as usize)) {
        return;
    }
    // SAFETY: the caller's contract.
    let current = unsafe { value_of(n, name) };
    ENGINE.with(|e| {
        let mut e = e.borrow_mut();
        let list = e.watchers.by_node.entry(n as usize).or_default();
        if let Some(existing) = list.iter_mut().find(|v| v.name == name) {
            existing.last = current;
        } else {
            list.push(WatchedVar {
                name: name.to_owned(),
                last: current,
            });
        }
    });
    // SAFETY: `n` was verified live after `drain_destroys()`.
    unsafe { node::at(n) }.css.set(CssNode::WATCHED_VARS, true);
}

/// Unsubscribes from changes of `name` on node `n`. Safe to call after `n` has been destroyed
/// (including from another thread via Gap 6): checks `by_node` before touching `node::at(n)`.
///
/// # Safety
///
/// On the UI thread, outside a layout, with no engine borrow held.
pub(crate) unsafe fn unwatch(n: *mut Node, name: &str) {
    if n.is_null() || name.is_empty() {
        return;
    }
    crate::ffi::drain_destroys();
    let clear_bit = ENGINE.with(|e| {
        let mut e = e.borrow_mut();
        let key = n as usize;
        let Some(list) = e.watchers.by_node.get_mut(&key) else {
            return false;
        };
        list.retain(|v| v.name != name);
        if list.is_empty() {
            e.watchers.by_node.remove(&key);
            e.watchers.dirty.remove(&key);
            true
        } else {
            false
        }
    });
    if clear_bit {
        // SAFETY: `n` was present in `by_node` after `drain_destroys()`, so it is live.
        unsafe { node::at(n) }.css.set(CssNode::WATCHED_VARS, false);
    }
}

struct FlushGuard;
impl Drop for FlushGuard {
    fn drop(&mut self) {
        FLUSHING.with(|f| f.set(false));
    }
}

/// Evaluates dirty watched nodes and notifies the per-node listener only for variables whose
/// computed value actually changed, and for destroyed watched nodes (`gone = true`).
///
/// # Safety
///
/// On the UI thread, outside a layout, with no engine borrow held.
pub(crate) unsafe fn flush_watchers() {
    if FLUSHING.with(Cell::get) {
        return;
    }
    let any = ENGINE.with(|e| {
        let w = &e.borrow().watchers;
        !w.dirty_is_empty() || !w.dead_is_empty()
    });
    if !any {
        return;
    }
    FLUSHING.with(|f| f.set(true));
    let _guard = FlushGuard;
    loop {
        // Drain off-thread destroys before taking `dirty`/`dead` (no node pointers held on stack):
        // `forget` moves destroyed watched nodes into `dead` and drops them from `dirty`, and keeps
        // host queues (`paint_queue`/`track_queue`) free of dead owners before any `restyle`.
        crate::ffi::drain_destroys();
        let (dirty, dead) = ENGINE.with(|e| {
            let mut e = e.borrow_mut();
            (
                std::mem::take(&mut e.watchers.dirty),
                std::mem::take(&mut e.watchers.dead),
            )
        });
        if dirty.is_empty() && dead.is_empty() {
            break;
        }
        if !dead.is_empty()
            && let Some(listener) = NODE_LISTENER.with(Cell::get)
        {
            for addr in dead {
                // Guard against address reuse (ABA): a new watched node already at `addr`
                // must not be evicted by a stale `gone` notification for the old node.
                if ENGINE.with(|e| e.borrow().watchers.by_node.contains_key(&addr)) {
                    continue;
                }
                // SAFETY: the listener's contract: callable on this thread outside a borrow.
                unsafe { listener(addr as *mut Node, std::ptr::null(), 0, true) };
            }
        }
        for addr in dirty {
            let n = addr as *mut Node;
            let names: Vec<String> = ENGINE.with(|e| {
                e.borrow()
                    .watchers
                    .by_node
                    .get(&addr)
                    .map(|list| list.iter().map(|v| v.name.clone()).collect())
                    .unwrap_or_default()
            });
            for name in names {
                // Re-check liveness before every `value_of`: a previous iteration's color
                // resolver, JS listener, or another thread could have destroyed `n`.
                if crate::ffi::is_pending_destroy(n)
                    || !ENGINE.with(|e| e.borrow().watchers.by_node.contains_key(&addr))
                {
                    break;
                }
                // SAFETY: `n` is still in `by_node` and not pending destroy, so it is live.
                let current = unsafe { value_of(n, &name) };
                let changed = ENGINE.with(|e| {
                    let mut e = e.borrow_mut();
                    let Some(list) = e.watchers.by_node.get_mut(&addr) else {
                        return false;
                    };
                    let Some(entry) = list.iter_mut().find(|v| v.name == name) else {
                        return false;
                    };
                    if entry.last != current {
                        entry.last = current;
                        true
                    } else {
                        false
                    }
                });
                if changed
                    && let Some(listener) = NODE_LISTENER.with(Cell::get)
                {
                    // SAFETY: the listener's contract: callable on this thread outside a borrow.
                    unsafe { listener(n, name.as_ptr().cast(), name.len(), false) };
                }
            }
        }
    }
}

/// A node's custom properties as CSS text, by name: for tests.
///
/// # Safety
///
/// `n` is live, on this thread.
pub(crate) unsafe fn properties_of(n: *mut Node) -> Vec<(String, String)> {
    // SAFETY: the caller's contract.
    unsafe { node::at(n) }
        .css
        .vars
        .iter()
        .map(|(k, v)| (k.to_owned(), Component::css_text(v)))
        .collect()
}
