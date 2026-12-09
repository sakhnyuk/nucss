//! The order of a parent's views: CSS's stacking order, one level at a time.
//!
//! In CSS a stacking context paints, after its own background: descendants with a negative
//! `z-index`, in-flow non-positioned boxes, positioned boxes with `z-index: auto` or `0` (and flex
//! and grid items with `z-index: 0`), then positive `z-index` — each group in order-modified
//! document order (CSS 2 Appendix E, CSS Position 3, CSS Flexbox §5.4). Hit-testing follows the same
//! order. `z-index` applies to positioned boxes and to flex and grid items.
//!
//! Views can be ordered among their siblings only (UIKit's subview order, Android's Z): here every
//! parent is a stacking context, and its children are ordered by those groups. A box doesn't rise
//! above its parent's later siblings as it can in CSS when the parent is no stacking context; a
//! negative `z-index` stays above its parent's background (docs/STACKING.md lists the differences
//! with their Chrome scenarios).
//!
//! The engine sends each child of a parent whose children are not in tree order its rank among
//! them (`-nuc-stack`, 0 the bottom one); a parent that was once out of order keeps sending ranks,
//! so a view NitroUI inserts by its siblings' places is put back where it belongs. A parent whose
//! children are in tree order costs nothing.

use css_paint::StyleValue;
use css_schema::StyleProp;
use taffy::{CoreStyle as _, Display, Position};

use crate::css::Engine;
use crate::node::{self, Node};

/// A node's stacking state, kept (in `Engine::stacks`, not in the node: nearly every node has none) only when it
/// has some.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Stack {
    /// Its computed `z-index` (`None`: `auto`).
    pub(crate) z: Option<i32>,
    /// The rank it was last sent among its siblings (`None`: none, tree order).
    pub(crate) sent: Option<u32>,
    /// Its children were out of tree order once: they keep getting ranks.
    pub(crate) restacked: bool,
    /// How it takes presses, as last sent (`-nuc-hit` bits; 0: a target, nothing sent).
    pub(crate) hit: u8,
}

/// `-nuc-hit`: the view itself is no target.
pub(crate) const HIT_NOT_SELF: u8 = 1;
/// `-nuc-hit`: no view of its subtree is one.
pub(crate) const HIT_NOT_BELOW: u8 = 2;

fn get(e: &Engine, n: *const Node) -> Option<&Stack> {
    if e.stacks.is_empty() {
        return None;
    }
    e.stacks.get(&(n as usize))
}

fn entry(e: &mut Engine, n: *const Node) -> &mut Stack {
    e.stacks.entry(n as usize).or_default()
}

/// Drops a node's state when nothing of it is left.
fn trim(e: &mut Engine, n: *const Node) {
    if get(e, n) == Some(&Stack::default()) {
        e.stacks.remove(&(n as usize));
    }
}

/// The computed `z-index` of a node (`None`: `auto`), for a child's `inherit`.
pub(crate) fn z_of(e: &Engine, n: *const Node) -> Option<i32> {
    // SAFETY: the callers pass live nodes.
    if !unsafe { &*n }.css.has_z() {
        return None;
    }
    get(e, n).and_then(|s| s.z)
}

/// What of a node's style its place among its siblings, and its children's places, depend on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Inputs {
    /// Its `position` is not `static` (CSS only: a node without CSS paints in tree order).
    positioned: bool,
    /// It lays its children out as flex or grid items: `z-index` and `order` apply to them.
    items: bool,
}

pub(crate) fn inputs(n: &Node) -> Inputs {
    Inputs {
        positioned: n
            .css
            .computed
            .as_deref()
            .is_some_and(|s| s.position() != Position::Static),
        items: lays_out_items(n),
    }
}

/// Whether a node's children are flex or grid items. A scroll view's anonymous content lays its
/// children out as the scroll view's.
fn lays_out_items(n: &Node) -> bool {
    let mut n = n;
    while (n.css.anonymous() || n.css.contents()) && !n.parent.is_null() {
        // SAFETY: a node's parent is live while it is.
        n = unsafe { &*n.parent };
    }
    matches!(n.styled().display(), Display::Flex | Display::Grid)
}

/// After a node's style changed: its parent orders it again when it became positioned or static,
/// it orders its children again when they became items or stopped being ones.
///
/// # Safety
///
/// `n` is a live node of this thread.
pub(crate) unsafe fn inputs_changed(e: &mut Engine, n: *mut Node, before: Inputs) {
    // SAFETY: the caller's contract.
    let node = unsafe { node::at(n) };
    let now = inputs(node);
    if now.positioned != before.positioned {
        mark(e, node.parent);
    }
    if now.items != before.items && !node.children.is_empty() {
        mark(e, n);
        if node.css.flat() {
            // A `contents` child's children are sorted by `order` only in a flex or grid container.
            // SAFETY: the caller's contract.
            unsafe { node::relist(n) };
        }
    }
}

/// A node's computed `z-index`; its parent orders it again when it changed.
///
/// # Safety
///
/// `n` is a live node of this thread.
pub(crate) unsafe fn set_z(e: &mut Engine, n: *mut Node, z: Option<i32>) {
    // SAFETY: the caller's contract.
    let node = unsafe { node::at(n) };
    if z.is_none() && !node.css.has_z() {
        return;
    }
    if z_of(e, n) == z {
        return;
    }
    node.css.set(crate::node::CssNode::HAS_Z, z.is_some());
    let parent = node.parent;
    entry(e, n).z = z;
    trim(e, n);
    mark(e, parent);
}

/// After `child` was inserted into or taken out of `parent`'s children.
///
/// # Safety
///
/// Both are live nodes of this thread.
pub(crate) unsafe fn children_changed(e: &mut Engine, parent: *mut Node, child: *mut Node) {
    let restacked = get(e, parent).is_some_and(|s| s.restacked);
    // SAFETY: the caller's contract.
    let p = unsafe { node::at(parent) };
    if self_off(p) {
        e.hit_dirty.push(parent);
    }
    // SAFETY: as above.
    let c = unsafe { node::at(child) };
    if c.parent != parent {
        // Taken out: its rank was among these siblings. Put somewhere else, it gets its new one in
        // the same delivery (the later value wins).
        if get(e, child).is_some_and(|s| s.sent.is_some()) {
            entry(e, child).sent = None;
            trim(e, child);
            crate::css::queue_engine_value(e, child, StyleProp::Stack, StyleValue::Null);
        }
        if restacked {
            mark(e, parent);
        }
        return;
    }
    if restacked || inputs(c).positioned || z_of(e, child).is_some() || c.css.order() != 0 {
        mark(e, parent);
    }
}

/// Orders `parent`'s children again after the restyle pass.
pub(crate) fn mark(e: &mut Engine, parent: *mut Node) {
    if !parent.is_null() {
        e.stack_dirty.push(parent);
    }
}

/// Where a child goes among its siblings, lowest first: its `z-index` (where it applies), its group
/// (0 negative, 1 in flow, 2 positioned or `z-index: 0`, 3 positive), its `order` (an item's). Ties
/// keep tree order.
fn key(e: &Engine, c: *const Node, items: bool) -> (i32, u8, i32) {
    // SAFETY: a node's children are live while it is.
    let child = unsafe { &*c };
    // A box with `display: contents` has no place of its own: its view goes where the highest of its children goes
    // (they are ordered among themselves inside it; in CSS they would be among its siblings).
    if child.css.contents() {
        return child.children.iter().map(|g| key(e, *g, items)).max().unwrap_or((0, 1, 0));
    }
    // A node without CSS paints in tree order, as NitroUI's providers have it.
    let Some(s) = child.css.computed.as_deref() else {
        return (0, 1, 0);
    };
    let positioned = s.position() != Position::Static;
    let out_of_flow = matches!(s.position(), Position::Absolute | Position::Fixed);
    let z = if positioned || items { z_of(e, c) } else { None };
    let order = if items && !out_of_flow { child.css.order() } else { 0 };
    match z {
        Some(z) if z < 0 => (z, 0, order),
        Some(z) if z > 0 => (z, 3, order),
        Some(_) => (0, 2, order),
        None if positioned => (0, 2, order),
        None => (0, 1, order),
    }
}

/// The ranks of `parent`'s children, bottom first (`ranks[r]` is the index of the child at rank `r`); `None` when
/// they are in tree order, found without allocating.
pub(crate) fn order(e: &Engine, parent: &Node) -> Option<Vec<u32>> {
    let items = lays_out_items(parent);
    let mut previous = (i32::MIN, 0, i32::MIN);
    let mut sorted = true;
    for c in &parent.children {
        let k = key(e, *c, items);
        if k < previous {
            sorted = false;
            break;
        }
        previous = k;
    }
    if sorted {
        return None;
    }
    let keys: Vec<(i32, u8, i32)> = parent.children.iter().map(|c| key(e, *c, items)).collect();
    let mut ranks: Vec<u32> = (0..keys.len() as u32).collect();
    ranks.sort_by_key(|i| keys[*i as usize]);
    Some(ranks)
}

/// After the restyle pass: the parents marked since the last one send their children's ranks, where
/// the children are out of tree order (or were once).
///
/// # Safety
///
/// Every marked node is live (destroyed nodes leave the list, `css::forget`), on this thread.
pub(crate) unsafe fn flush(e: &mut Engine) {
    if e.stack_dirty.is_empty() {
        return;
    }
    let mut dirty = std::mem::take(&mut e.stack_dirty);
    dirty.sort_unstable();
    dirty.dedup();
    for p in dirty {
        // SAFETY: the caller's contract.
        let parent = unsafe { node::at(p) };
        let restacked = get(e, p).is_some_and(|s| s.restacked);
        let ranks = match order(e, parent) {
            Some(ranks) => ranks,
            None if restacked => (0..parent.children.len() as u32).collect(),
            None => continue,
        };
        entry(e, p).restacked = true;
        for (r, i) in ranks.iter().enumerate() {
            let c = parent.children[*i as usize];
            let r = r as u32;
            if get(e, c).and_then(|s| s.sent) != Some(r) {
                entry(e, c).sent = Some(r);
                crate::css::queue_engine_value(e, c, StyleProp::Stack, StyleValue::Int(r as i32));
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------
// How a view takes presses (`-nuc-hit`).
//
// CSS: `pointer-events: none` and `visibility: hidden` (or `collapse`) make the box itself no target of a press; a
// descendant whose own value is `auto` / `visible` still is (both inherit, so a descendant is no target unless it
// says so). A view gets bit 1 when it is no target, and bit 2 when nothing in its subtree is one either: a painter
// can then switch the whole subtree off with the platform's own switch (`isUserInteractionEnabled`), which acts on
// a subtree; bit 1 alone needs the view to let presses through to what is under it while its children take theirs.

/// Whether a node itself is no target of a press: its computed `pointer-events: none`, `visibility: hidden`, or
/// `display: contents` (no box of its own).
pub(crate) fn self_off(n: &Node) -> bool {
    n.css.off()
}

/// [`self_off`] from the node's style, kept in its `OFF` flag when its style or `contents` changes.
pub(crate) fn compute_off(n: &mut Node) {
    let off = n.css.contents() || n.css.paint_inherited.as_deref().is_some_and(|p| p.no_pointer() || p.hidden());
    n.css.set(crate::node::CssNode::OFF, off);
}

fn hit_of(e: &Engine, n: *const Node) -> u8 {
    get(e, n).map_or(0, |s| s.hit)
}

/// After a node's inherited paint changed: its hit bits are computed again when it became, or stopped being, a
/// target (and its scroll content's, which is its own box here).
///
/// # Safety
///
/// `n` is a live node of this thread.
pub(crate) unsafe fn off_changed(e: &mut Engine, n: *mut Node, before: bool) {
    // SAFETY: the caller's contract.
    let node = unsafe { node::at(n) };
    if self_off(node) == before {
        return;
    }
    e.hit_dirty.push(n);
    for c in &node.children {
        // SAFETY: a node's children are live while it is.
        if unsafe { &**c }.css.anonymous() {
            e.hit_dirty.push(*c);
        }
    }
}

/// The bits a node has now, from its own value and its children's last bits.
fn bits(e: &Engine, n: &Node) -> u8 {
    if !self_off(n) {
        return 0;
    }
    // A text's runs are no views: nothing below it can be a target.
    // SAFETY: a node's children are live while it is.
    let below = n.children.iter().all(|c| unsafe { &**c }.css.run() || hit_of(e, *c) & HIT_NOT_BELOW != 0);
    if below { HIT_NOT_SELF | HIT_NOT_BELOW } else { HIT_NOT_SELF }
}

fn depth(mut n: *mut Node) -> usize {
    let mut d = 0;
    while !n.is_null() {
        // SAFETY: a node's parent is live while it is.
        n = unsafe { node::at(n) }.parent;
        d += 1;
    }
    d
}

/// After the restyle pass: the marked nodes' hit bits, deepest first; a node whose "nothing below" bit changed
/// has its parent's computed again.
///
/// # Safety
///
/// As [`flush`].
pub(crate) unsafe fn flush_hits(e: &mut Engine) {
    while !e.hit_dirty.is_empty() {
        let mut dirty: Vec<(usize, *mut Node)> = std::mem::take(&mut e.hit_dirty).into_iter().map(|n| (depth(n), n)).collect();
        dirty.sort_unstable_by(|a, b| b.cmp(a));
        dirty.dedup();
        for (_, n) in dirty {
            // SAFETY: the caller's contract.
            let node = unsafe { node::at(n) };
            let now = bits(e, node);
            let was = hit_of(e, n);
            if now == was {
                continue;
            }
            entry(e, n).hit = now;
            trim(e, n);
            let value = if now == 0 { StyleValue::Null } else { StyleValue::Int(i32::from(now)) };
            crate::css::queue_engine_value(e, n, StyleProp::Hit, value);
            if (now ^ was) & HIT_NOT_BELOW != 0 && !node.parent.is_null() {
                // SAFETY: as above.
                if self_off(unsafe { node::at(node.parent) }) {
                    e.hit_dirty.push(node.parent);
                }
            }
        }
    }
}
