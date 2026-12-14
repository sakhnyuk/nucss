//! Styled runs inside a text: a text's nested texts, as elements for the cascade and as ranges for the painter.
//!
//! A label draws one string. A nested text (React's `<Text>` inside a `<Text>`) is a host instance of the package's
//! run class with a layout node like any view's, linked under its text's node by NitroUI's renderer
//! (`NLAppendChild`), and with no view of its own on screen. `nuc_node_set_element(node, NUCElementTextRun)` says a
//! node is such a **run**:
//!
//! - for selectors and the cascade a run is an element like any other (`css.rs` walks and matches it as it does a
//!   view's node): `.note Text`, `:nth-child()` among runs, `:has()` on the text, attributes, `:active`, inheritance,
//!   custom properties, `em`;
//! - for layout, frames and stacking it is nothing: the text stays a measured leaf (`Node::layout_children`), a run
//!   gets no frame and no paint of its own.
//!
//! The text's class assembles the label's string from its own strings and its runs' and tells the engine the
//! pieces: which range of the string is in which run ([`set_pieces`]). After a restyle pass the engine composes, for
//! every piece, what its runs change against the text's own styles, and sends the list to the text's painter as one
//! value, `-nuc-runs` ([`flush`]). The painter lays the styles over those ranges of the label's string; the label
//! measures and breaks lines as it does any text.
//!
//! A press: the class finds the character under a touch and tells the engine ([`touch`]), which keeps `:active` on
//! the runs around it and calls the listener when a press ends on an element that can be pressed.

use std::collections::HashMap;
use std::sync::Arc;

use css_match::FxBuild;
use css_paint::{RunSpan, Runs, StyleValue};
use css_schema::{State, Style as Decl, StyleProp};

use crate::css::{self, ENGINE, Engine};
use crate::node::{self, CssNode, Node};

type PaintList = Vec<(StyleProp, StyleValue)>;

/// Receives a press: the id its component gave the pressed element (`nuc_node_set_press`), and `false`; or, with
/// `true`, the id of an element that is gone.
pub(crate) type PressListener = unsafe extern "C" fn(u32, bool);

/// The engine's texts with runs.
#[derive(Default)]
pub(crate) struct Texts {
    by_node: HashMap<usize, Box<Text>, FxBuild>,
    /// A run's inline declarations, by run node.
    inline: HashMap<usize, Vec<Decl>, FxBuild>,
    /// The properties a run's rules declare that a run doesn't take, by run node.
    dropped: HashMap<usize, Vec<StyleProp>, FxBuild>,
    /// The elements that can be pressed (texts and runs), with the ids their components gave them.
    press: HashMap<usize, u32, FxBuild>,
    /// Texts whose value must be composed again after the restyle pass.
    due: Vec<*mut Node>,
    /// Ids of pressable elements that were destroyed, to tell the listener.
    dead: Vec<u32>,
    listener: Option<PressListener>,
}

impl Texts {
    /// A run's inline declarations.
    pub(crate) fn inline_of(&self, run: *mut Node) -> Vec<Decl> {
        if self.inline.is_empty() {
            return Vec::new();
        }
        self.inline.get(&(run as usize)).cloned().unwrap_or_default()
    }

    /// Keeps what a run's rules declare that a run doesn't take.
    pub(crate) fn set_dropped(&mut self, run: *mut Node, props: Vec<StyleProp>) {
        if props.is_empty() {
            if !self.dropped.is_empty() {
                self.dropped.remove(&(run as usize));
            }
        } else {
            self.dropped.insert(run as usize, props);
        }
    }

    /// A text with runs (or one that can be pressed) or a run is going away: what was kept for it goes, and the
    /// listener hears of its id. Other nodes have nothing here (`css::forget` asks by the node's flags).
    pub(crate) fn forget(&mut self, n: *mut Node) {
        let key = n as usize;
        if !self.press.is_empty()
            && let Some(id) = self.press.remove(&key)
        {
            self.dead.push(id);
        }
        if !self.by_node.is_empty() {
            self.by_node.remove(&key);
        }
        if !self.inline.is_empty() {
            self.inline.remove(&key);
        }
        if !self.dropped.is_empty() {
            self.dropped.remove(&key);
        }
        if !self.due.is_empty() {
            self.due.retain(|d| *d != n);
        }
    }

    /// The stylesheet changed: every live text with runs recomposes its value so `Runs::TOUCHES`
    /// reflects `:active` rules added or removed on its runs even when base styles did not change.
    pub(crate) fn sheet_changed(&mut self) {
        if self.by_node.is_empty() {
            return;
        }
        self.due.extend(self.by_node.keys().map(|&k| k as *mut Node));
    }

    /// How many entries the engine keeps for texts and runs (texts, inline styles, dropped lists, press ids): for
    /// tests.
    pub(crate) fn sizes(&self) -> [usize; 4] {
        [self.by_node.len(), self.inline.len(), self.dropped.len(), self.press.len()]
    }
}

/// What the engine keeps for a text with runs.
#[derive(Default)]
struct Text {
    /// The pieces of its string that are inside a run, in string order.
    pieces: Vec<Piece>,
    /// The value its painter has.
    sent: Option<Arc<Runs>>,
    /// The press in progress.
    pressed: Option<Pressed>,
}

/// A piece of the string: UTF-16 units, and the innermost run it is in (a node's address; looked up among the
/// text's runs before it is used).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Piece {
    pub(crate) start: u32,
    pub(crate) end: u32,
    pub(crate) run: *mut Node,
}

struct Pressed {
    /// The innermost run under the touch at its start; null for none (the text's own content).
    run: *mut Node,
    /// The element the press is for, the touch must stay on: a run, or null for the text itself or for nothing.
    on: *mut Node,
    /// The id of what the press is for; 0 for nothing (only `:active` is kept).
    target: u32,
}

// ---------------------------------------------------------------------------------------------
// Runs in the tree.

/// The text a run is in: its nearest ancestor that is no run; null for a run in no text yet.
///
/// # Safety
///
/// `n` is live (or null), on this thread.
unsafe fn text_of(mut n: *mut Node) -> *mut Node {
    // SAFETY: the caller's contract; a node's parent is live while it is.
    while !n.is_null() && unsafe { node::at(n) }.css.run() {
        n = unsafe { node::at(n) }.parent;
    }
    // A run under something that is no text (a view) styles nothing.
    // SAFETY: as above.
    if !n.is_null() && !unsafe { node::at(n) }.has_measure() {
        return std::ptr::null_mut();
    }
    n
}

/// A text's runs in tree order, each with the index of its parent run (-1: a child of the text).
///
/// # Safety
///
/// `t` and its descendants are live, on this thread.
unsafe fn runs_of(t: *mut Node) -> Vec<(*mut Node, i32)> {
    unsafe fn visit(n: *mut Node, parent: i32, out: &mut Vec<(*mut Node, i32)>) {
        // SAFETY: the caller's contract.
        for c in &unsafe { node::at(n) }.children {
            // SAFETY: a node's children are live while it is.
            if unsafe { node::at(*c) }.css.run() {
                let at = out.len() as i32;
                out.push((*c, parent));
                // SAFETY: as above.
                unsafe { visit(*c, at, out) };
            }
        }
    }
    let mut out = Vec::new();
    // SAFETY: the caller's contract.
    unsafe { visit(t, -1, &mut out) };
    out
}

/// Marks a text for a new value and a new measurement: its runs or its pieces changed.
///
/// # Safety
///
/// `t` is a live text, on this thread; no borrow of the engine is held.
unsafe fn content_changed(t: *mut Node) {
    // SAFETY: the caller's contract.
    unsafe {
        node::at(t).css.set(CssNode::RUNS, true);
        node::mark_dirty(t);
    }
    ENGINE.with(|e| e.borrow_mut().runs.due.push(t));
}

/// A run was linked under `parent` (`NLAppendChild`, `NLInsertBefore`).
///
/// # Safety
///
/// Both are live, on this thread; no borrow of the engine is held.
pub(crate) unsafe fn linked(parent: *mut Node) {
    // SAFETY: the caller's contract.
    let t = unsafe { text_of(parent) };
    if !t.is_null() {
        // SAFETY: as above.
        unsafe { content_changed(t) };
    }
}

/// A run was taken out of `parent` (`NLRemoveChild`, or its destruction): a press in progress ends.
///
/// # Safety
///
/// Both are live, on this thread; no borrow of the engine is held.
pub(crate) unsafe fn unlinked(parent: *mut Node) {
    // SAFETY: the caller's contract.
    let t = unsafe { text_of(parent) };
    if t.is_null() {
        return;
    }
    let pressed = ENGINE.with(|e| e.borrow_mut().runs.by_node.get_mut(&(t as usize)).and_then(|x| x.pressed.take()));
    if let Some(p) = pressed {
        // SAFETY: the pressed run is live: a run leaves the press before it is freed (here).
        unsafe { set_active(p.run, false) };
    }
    // SAFETY: as above.
    unsafe { content_changed(t) };
}

/// Sets which pieces of a text's string are in which run. The text's class calls it whenever it assembled the
/// string again.
///
/// # Safety
///
/// `t` is a live node on this thread, outside a layout.
pub(crate) unsafe fn set_pieces(t: *mut Node, pieces: &[Piece]) {
    let changed = ENGINE.with(|e| {
        let mut e = e.borrow_mut();
        if pieces.is_empty() && !e.runs.by_node.contains_key(&(t as usize)) {
            return false;
        }
        let text = e.runs.by_node.entry(t as usize).or_default();
        if text.pieces == pieces {
            return false;
        }
        text.pieces = pieces.to_vec();
        true
    });
    if changed {
        // SAFETY: the caller's contract.
        unsafe {
            node::at(t).css.set(CssNode::RUNS, true);
        }
        ENGINE.with(|e| e.borrow_mut().runs.due.push(t));
    }
}

/// Says an element (a text or a run) can be pressed, with the id the listener gets; 0: it can't.
///
/// # Safety
///
/// `n` is a live node on this thread, outside a layout.
pub(crate) unsafe fn set_press(n: *mut Node, id: u32) {
    // Only a text (a measured node) or a run: what is kept for a node is found again by its flags (`css::forget`).
    // SAFETY: the caller's contract.
    let node = unsafe { node::at(n) };
    if !node.css.run() && !node.has_measure() {
        return;
    }
    let changed = ENGINE.with(|e| {
        let mut e = e.borrow_mut();
        let key = n as usize;
        if id == 0 { e.runs.press.remove(&key).is_some() } else { e.runs.press.insert(key, id) != Some(id) }
    });
    if !changed {
        return;
    }
    // SAFETY: the caller's contract.
    let t = unsafe { text_of(n) };
    if !t.is_null() {
        // SAFETY: as above.
        unsafe { node::at(t) }.css.set(CssNode::RUNS, true);
        // Whether the text takes touches is part of its value.
        ENGINE.with(|e| e.borrow_mut().runs.due.push(t));
    }
}

/// Sets a run's inline style: the declarations its component's props make.
///
/// # Safety
///
/// `n` is a live node on this thread, outside a layout.
pub(crate) unsafe fn set_inline(n: *mut Node, inline: Vec<Decl>) {
    let changed = ENGINE.with(|e| {
        let mut e = e.borrow_mut();
        let key = n as usize;
        if inline.is_empty() {
            e.runs.inline.remove(&key).is_some()
        } else if e.runs.inline.get(&key) == Some(&inline) {
            false
        } else {
            e.runs.inline.insert(key, inline);
            true
        }
    });
    if changed {
        // SAFETY: the caller's contract.
        unsafe { css::mark(n, false) };
    }
}

/// A run's styles changed, or its text's own: the text's value is composed again after this restyle pass.
pub(crate) fn changed(e: &mut Engine, n: *mut Node) {
    // SAFETY: called from the restyle pass with a live node.
    let t = unsafe { text_of(n) };
    if !t.is_null() {
        e.runs.due.push(t);
    }
}

// ---------------------------------------------------------------------------------------------
// The value for the painter.

/// The properties that don't inherit and that an outer run's box still shows on an inner run's text.
const CARRIED: [StyleProp; 2] = [StyleProp::BackgroundColor, StyleProp::Opacity];
/// A decoration line's styles.
const LINE: [StyleProp; 3] =
    [StyleProp::TextDecorationLine, StyleProp::TextDecorationStyle, StyleProp::TextDecorationColor];

fn get(list: &[(StyleProp, StyleValue)], p: StyleProp) -> Option<&StyleValue> {
    list.iter().find(|(q, _)| *q == p).map(|(_, v)| v)
}

/// Whether a list draws a decoration line.
fn has_line(list: &[(StyleProp, StyleValue)]) -> bool {
    matches!(get(list, StyleProp::TextDecorationLine), Some(v) if !matches!(v, StyleValue::Null | StyleValue::Keyword(0)))
}

/// A run's styles as its pieces show them: its own computed list (which holds what it inherits), and what the box
/// around it still shows on it. `above` is the parent run's list as made here, or for a child of the text what a
/// piece of the text outside every run has.
///
/// - A background and an opacity of the parent run.
/// - The decoration line around it, when it declares `none` itself: a decoration propagates to the boxes inside in
///   the color of the box that declares it, and a descendant can't remove it (CSS Text Decoration 3 §2). `css-paint`
///   hands a line down already; this keeps it under a run that says `text-decoration-line: none`.
fn shown(own: &[(StyleProp, StyleValue)], above: &[(StyleProp, StyleValue)]) -> PaintList {
    let mut list: PaintList = own.to_vec();
    for p in CARRIED {
        if get(&list, p).is_none()
            && let Some(v) = get(above, p)
        {
            list.push((p, v.clone()));
        }
    }
    if has_line(above) && !has_line(&list) {
        list.retain(|(p, _)| !LINE.contains(p));
        for p in LINE {
            if let Some(v) = get(above, p) {
                list.push((p, v.clone()));
            }
        }
    }
    list.sort_by_key(|(p, _)| p.code());
    list
}

/// A text's value from its runs' styles.
///
/// # Safety
///
/// The text and its runs are live, on this thread.
unsafe fn value_of(e: &mut Engine, t: *mut Node, text: &Text, inherited: &css_paint::Inherited) -> Runs {
    // SAFETY: the caller's contract.
    let node = unsafe { node::at(t) };
    // SAFETY: as above.
    let runs = unsafe { runs_of(t) };
    let base = css::run_base(e, node, inherited);
    let mut lists: Vec<PaintList> = Vec::with_capacity(runs.len());
    for (run, parent) in &runs {
        // SAFETY: the caller's contract.
        let own = unsafe { node::at(*run) }.css.paint_slice();
        let list = shown(own, usize::try_from(*parent).ok().map_or(&base, |p| &lists[p]));
        lists.push(list);
    }
    // What each run changes against a piece of the text outside any run.
    let diffs: Vec<PaintList> = lists.iter().map(|l| css_paint::diff(&base, l)).collect();
    let mut spans: Vec<RunSpan> = Vec::new();
    for piece in &text.pieces {
        // A piece names its run by address: only a run that is the text's now is read.
        let Some(at) = runs.iter().position(|(r, _)| *r == piece.run) else { continue };
        let styles = &diffs[at];
        if styles.is_empty() || piece.end <= piece.start {
            continue;
        }
        match spans.last_mut() {
            Some(last) if last.end == piece.start && last.styles == *styles => last.end = piece.end,
            _ => spans.push(RunSpan { start: piece.start, end: piece.end, styles: styles.clone() }),
        }
    }
    let mut dropped: Vec<StyleProp> = Vec::new();
    let mut touches = e.runs.press.contains_key(&(t as usize));
    for (run, _) in &runs {
        // SAFETY: as above.
        let css = &unsafe { node::at(*run) }.css;
        touches |= e.runs.press.contains_key(&(*run as usize)) || css::node_states_in(e, css) & State::PRESSED != 0;
        if let Some(props) = e.runs.dropped.get(&(*run as usize)) {
            for p in props {
                if !dropped.contains(p) {
                    dropped.push(*p);
                }
            }
        }
    }
    dropped.sort_by_key(|p| p.code());
    Runs { flags: if touches { Runs::TOUCHES } else { 0 }, dropped, spans }
}

/// What of a value sizes the text: its pieces with their styles that do.
fn metrics(runs: Option<&Runs>) -> Vec<(u32, u32, PaintList)> {
    let Some(runs) = runs else { return Vec::new() };
    runs.spans
        .iter()
        .filter_map(|s| {
            let styles: PaintList =
                s.styles.iter().filter(|(p, _)| css_paint::affects_text_size(*p)).cloned().collect();
            (!styles.is_empty()).then_some((s.start, s.end, styles))
        })
        .collect()
}

/// After a restyle pass: the texts whose runs' styles or pieces changed get their value composed again, and it is
/// queued for their painter when it changed. A text whose runs now size it otherwise is measured again.
///
/// # Safety
///
/// Every text in the list is live (a destroyed one leaves it), on this thread.
pub(crate) unsafe fn flush(e: &mut Engine) {
    if e.runs.due.is_empty() {
        return;
    }
    let mut due = std::mem::take(&mut e.runs.due);
    due.sort_unstable();
    due.dedup();
    for t in due {
        let mut text = e.runs.by_node.remove(&(t as usize)).unwrap_or_default();
        // SAFETY: the caller's contract.
        let inherited = unsafe { node::at(t) }.css.paint_inherited.clone();
        if let Some(inherited) = inherited {
            // SAFETY: as above.
            let value = unsafe { value_of(e, t, &text, &inherited) };
            let nothing = text.sent.is_none() && value == Runs::default();
            if !nothing && text.sent.as_deref() != Some(&value) {
                if metrics(text.sent.as_deref()) != metrics(Some(&value)) {
                    // SAFETY: as above.
                    unsafe { node::mark_dirty(t) };
                }
                let value = Arc::new(value);
                text.sent = Some(Arc::clone(&value));
                css::queue_engine_value(e, t, StyleProp::Runs, StyleValue::Runs(value));
            }
        }
        e.runs.by_node.insert(t as usize, text);
    }
}

// ---------------------------------------------------------------------------------------------
// Presses.

/// The phases of a touch on a text (`nuc_text_touch`).
pub(crate) mod phase {
    pub(crate) const DOWN: u8 = 0;
    pub(crate) const MOVE: u8 = 1;
    pub(crate) const UP: u8 = 2;
}

pub(crate) fn set_listener(listener: Option<PressListener>) {
    ENGINE.with(|e| {
        let mut e = e.borrow_mut();
        if e.runs.listener.is_some() || listener.is_none() {
            // Replacing or removing a listener starts a fresh JS id space (e.g. a reloaded bundle):
            // drop stale press registrations and queued dead-id notifications so late GC of nodes
            // from the previous bundle cannot delete or trigger handlers in the new registry.
            e.runs.press.clear();
            e.runs.dead.clear();
            for text in e.runs.by_node.values_mut() {
                text.pressed = None;
            }
        }
        e.runs.listener = listener;
    });
}

/// Tells the listener of the pressable elements that are gone.
pub(crate) fn tell_dead() {
    let (listener, dead) = ENGINE.with(|e| {
        let mut e = e.borrow_mut();
        if e.runs.dead.is_empty() {
            return (None, Vec::new());
        }
        (e.runs.listener, std::mem::take(&mut e.runs.dead))
    });
    if let Some(listener) = listener {
        for id in dead {
            // SAFETY: the package registered the function for exactly this call; no borrow of the engine is held.
            unsafe { listener(id, true) };
        }
    }
}

/// Whether run `inner` (or null) is `outer` or inside it.
///
/// # Safety
///
/// Both are live runs of one text (or null), on this thread.
unsafe fn within(mut inner: *mut Node, outer: *mut Node) -> bool {
    // SAFETY: the caller's contract.
    while !inner.is_null() && unsafe { node::at(inner) }.css.run() {
        if inner == outer {
            return true;
        }
        inner = unsafe { node::at(inner) }.parent;
    }
    false
}

/// Switches `:active` on a run (or null: none) and the runs around it; whether a state changed.
///
/// # Safety
///
/// `run` is a live run (or null), on this thread; no borrow of the engine is held.
unsafe fn set_active(mut run: *mut Node, on: bool) -> bool {
    let bit = State::PRESSED as u8;
    let mut any = false;
    // SAFETY: the caller's contract.
    while !run.is_null() && unsafe { node::at(run) }.css.run() {
        // SAFETY: as above.
        let states = unsafe { node::at(run) }.css.states;
        let next = if on { states | bit } else { states & !bit };
        if next != states {
            // SAFETY: as above.
            unsafe { crate::css_ffi::nuc_node_set_states(run, next) };
            any = true;
        }
        // SAFETY: as above.
        run = unsafe { node::at(run) }.parent;
    }
    any
}

/// A touch on a text with runs: `offset` is the character under it (UTF-16 units of the text's string), or -1
/// when it is on no character. Down starts a press, a move that leaves the pressed element ends it, up completes
/// it (the listener is called), cancel ends it. Whether a press is in progress for something that can be pressed
/// (after up: whether one was completed).
///
/// # Safety
///
/// `t` is a live node on this thread, outside a layout.
pub(crate) unsafe fn touch(t: *mut Node, offset: i32, phase: u8) -> bool {
    tell_dead();
    // SAFETY: the caller's contract.
    let runs = unsafe { runs_of(t) };
    // The innermost run of the piece under the touch, when it is one of the text's now.
    let run_at = |text: &Text| -> *mut Node {
        let Ok(offset) = u32::try_from(offset) else { return std::ptr::null_mut() };
        text.pieces
            .iter()
            .find(|p| p.start <= offset && offset < p.end)
            .map(|p| p.run)
            .filter(|r| runs.iter().any(|(n, _)| n == r))
            .unwrap_or(std::ptr::null_mut())
    };
    let Some(mut text) = ENGINE.with(|e| e.borrow_mut().runs.by_node.remove(&(t as usize))) else {
        return false;
    };
    // What a press on `run` is for: the innermost element around it that can be pressed (a run, or null for the
    // text), with its id; 0 for nothing.
    let target = |mut run: *mut Node| -> (*mut Node, u32) {
        ENGINE.with(|e| {
            let e = e.borrow();
            // SAFETY: the runs are live.
            while !run.is_null() && unsafe { node::at(run) }.css.run() {
                if let Some(id) = e.runs.press.get(&(run as usize)) {
                    return (run, *id);
                }
                run = unsafe { node::at(run) }.parent;
            }
            (std::ptr::null_mut(), e.runs.press.get(&(t as usize)).copied().unwrap_or(0))
        })
    };
    let mut restyle = false;
    let mut fire: Option<u32> = None;
    let mut result = false;
    match phase {
        phase::DOWN => {
            if let Some(old) = text.pressed.take() {
                // SAFETY: the caller's contract; a pressed run is live (`unlinked`).
                restyle |= unsafe { set_active(old.run, false) };
            }
            let run = run_at(&text);
            let (on, target) = target(run);
            // SAFETY: as above.
            restyle |= unsafe { set_active(run, true) };
            if !run.is_null() || target != 0 {
                // With nothing to press, `:active` holds while the touch is on the run it started on.
                text.pressed = Some(Pressed { run, on: if target == 0 { run } else { on }, target });
            }
            result = target != 0;
        }
        phase::MOVE => {
            if let Some(p) = &text.pressed {
                // A run's press holds while the touch is on that run; the text's own wherever the touch is in it.
                // SAFETY: as above.
                let holds = p.on.is_null() || unsafe { within(run_at(&text), p.on) };
                if holds {
                    result = p.target != 0;
                } else {
                    // SAFETY: as above.
                    restyle |= unsafe { set_active(p.run, false) };
                    text.pressed = None;
                }
            }
        }
        phase::UP => {
            if let Some(p) = text.pressed.take() {
                // SAFETY: as above.
                restyle |= unsafe { set_active(p.run, false) };
                if p.target != 0 {
                    fire = Some(p.target);
                    result = true;
                }
            }
        }
        _ => {
            if let Some(p) = text.pressed.take() {
                // SAFETY: as above.
                restyle |= unsafe { set_active(p.run, false) };
            }
        }
    }
    let listener = ENGINE.with(|e| {
        let mut e = e.borrow_mut();
        e.runs.by_node.insert(t as usize, text);
        e.runs.listener
    });
    if restyle {
        // The renderer doesn't know of the change: the text's tree is laid out again, as for a view's state.
        // SAFETY: the caller's contract.
        unsafe { css::relayout_root_of(t, false) };
    }
    if let (Some(id), Some(listener)) = (fire, listener) {
        // SAFETY: the package registered the function for exactly this call; no borrow of the engine is held.
        unsafe { listener(id, false) };
    }
    result
}

/// How many entries the engine keeps for texts and runs on this thread: for tests.
pub(crate) fn sizes() -> [usize; 4] {
    ENGINE.with(|e| e.borrow().runs.sizes())
}
