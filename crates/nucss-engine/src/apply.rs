//! After a solve: frames snapped to the pixel grid and delivered to the views.
//!
//! Snapping follows Yoga's `roundLayoutResultsToPixelGrid` (yoga/algorithm/PixelGrid.cpp in
//! NitroUI's Yoga provider), so a node no CSS styles gets the frame NitroUI's Yoga provider
//! gives it: positions are rounded relative to the parent, sizes as the difference of the
//! rounded absolute edges, and a measured leaf (text) is never rounded down.

use std::collections::HashMap;

use taffy::NodeId;

use crate::ffi::{NLFrame, NLInsets};
use crate::node::{self, Node, id};

/// Snaps the layout of the tree under `root` and gives every view whose frame or content insets
/// changed its new frame. The root's frame is placed at (0, 0), as the Yoga provider does.
///
/// # Safety
///
/// `root` and every node below it are live, on this thread, with no other references.
pub(crate) unsafe fn apply(root: *mut Node) {
    if crate::ffi::drain_destroys().contains(&(root as usize)) {
        // SAFETY: outside a layout, no engine borrow held.
        unsafe { crate::values::flush_watchers() };
        return;
    }
    let mut bases = Bases::default();
    // SAFETY: the caller's contract.
    unsafe {
        visit(root, root, (0.0, 0.0), &mut bases, false);
        // Paint that waited for the box may hold a value for later (a discrete transition).
        crate::motion::reschedule();
        // Per-node custom property watchers run after layout finishes (never mid-`NLSolve`).
        crate::values::flush_watchers();
    }
}

/// Where the containing blocks of out-of-flow nodes are, unrounded and absolute: a hoisted
/// node's layout is relative to its containing block, which may be above its parent. Keyed by
/// node address with FxHash: every visited node looks itself up (std's SipHash showed in the
/// profiles), and the map is empty unless a node has out-of-flow children.
type Bases = HashMap<NodeId, (f64, f64), css_match::FxBuild>;

/// # Safety
///
/// As [`apply`].
unsafe fn visit(
    n: *mut Node,
    root: *mut Node,
    parent_abs: (f64, f64),
    bases: &mut Bases,
    forced: bool,
) {
    // SAFETY: the caller's contract.
    let node = unsafe { node::at(n) };
    // Only what changed since the last delivery: a node no layout, owner or paint touched, with
    // nothing touched below and its parent where it was, keeps its frames.
    let hoisted_base = !bases.is_empty() && bases.contains_key(&id(n));
    if !forced && !node.touched && !node.touched_below && !hoisted_base {
        return;
    }
    let deliver = forced || node.touched || hoisted_base;
    let below = node.touched_below;
    node.touched = false;
    node.touched_below = false;
    node.dirty = false;
    let mut rtl_scroll_x = 0.0;
    if node.css.anonymous && !node.parent.is_null() {
        // A scroll view's content has no box in the layout: it spans the scroll view's
        // scrollable overflow, from its padding box's corner (CSS Overflow 3 §2.2) — along the
        // axes the user can scroll. Along an axis its `overflow` closes (`hidden`, `clip`) it is
        // as large as the scrollport: the platform's scroll view pans wherever its content is
        // larger than itself, and has nothing else to tell it an axis is closed. (Chrome's
        // `scrollWidth` counts the overflow of a `hidden` axis too: a script can scroll it.)
        // SAFETY: as above.
        let parent = unsafe { node::at(node.parent) };
        let (lock_x, lock_y) = parent.css.locks();
        let p = parent.layout;
        let padding_box = taffy::Size {
            width: p.size.width - p.border.left - p.border.right - p.scrollbar_size.width,
            height: p.size.height - p.border.top - p.border.bottom - p.scrollbar_size.height,
        };
        let overflow_x = if lock_x { 0.0 } else { p.scroll_width() };
        // In RTL, Taffy lays out horizontal scroll overflow into negative x (`is_reversed().x`);
        // native scroll views pan only over `[0 .. contentWidth]`, so children shift right by
        // `scroll_width()` and the native scroller starts at the right edge.
        if !lock_x && p.scrollable_overflow_rect.is_reversed().x {
            rtl_scroll_x = f64::from(overflow_x);
        }
        node.layout.location = taffy::Point {
            x: p.border.left,
            y: p.border.top,
        };
        node.layout.size = taffy::Size {
            width: (padding_box.width + overflow_x).max(0.0),
            height: (padding_box.height + if lock_y { 0.0 } else { p.scroll_height() }).max(0.0),
        };
        node.layout.padding = taffy::Rect::zero();
        node.layout.border = taffy::Rect::zero();
        node.layout.margin = taffy::Rect::zero();
    }
    if node::any_flagged() && node.css.contents() && !node.parent.is_null() {
        // `display: contents` has no box in the layout: its view spans the border box of the box its children are laid
        // out in, from that box's corner, so their frames, relative to that box, are right inside it, and they can be
        // pressed wherever they are (the view itself takes no press: `-nuc-hit`).
        // SAFETY: as above.
        let host = unsafe { node::at(node.layout_parent()) }.layout;
        node.layout.location = taffy::Point { x: 0.0, y: 0.0 };
        node.layout.size = host.size;
        node.layout.padding = taffy::Rect::zero();
        node.layout.border = taffy::Rect::zero();
        node.layout.margin = taffy::Rect::zero();
    }
    let layout = node.layout;
    // The layout places a scroll view's children in the scroll view: relative to its content,
    // they move by the content's offset (and right by `scroll_width()` in an RTL horizontal
    // scroll view so negative-x overflow sits inside `[0 .. contentWidth]`).
    let shift = if node.parent.is_null() {
        (0.0, 0.0)
    } else {
        // SAFETY: as above.
        let p = unsafe { node::at(node.parent) };
        if p.css.anonymous {
            let rtl_x = if !p.parent.is_null() {
                // SAFETY: as above.
                let scroller = unsafe { node::at(p.parent) };
                let (lock_x, _) = scroller.css.locks();
                if !lock_x && scroller.layout.scrollable_overflow_rect.is_reversed().x {
                    f64::from(scroller.layout.scroll_width())
                } else {
                    0.0
                }
            } else {
                0.0
            };
            (
                f64::from(p.layout.location.x) - rtl_x,
                f64::from(p.layout.location.y),
            )
        } else {
            (0.0, 0.0)
        }
    };
    // Unrounded, relative to the parent.
    let base = if hoisted_base { bases.remove(&id(n)) } else { None };
    let (left, top) = match base {
        Some((bx, by)) => (
            bx + f64::from(layout.location.x) - parent_abs.0,
            by + f64::from(layout.location.y) - parent_abs.1,
        ),
        None => (
            f64::from(layout.location.x) - shift.0,
            f64::from(layout.location.y) - shift.1,
        ),
    };
    let abs = (parent_abs.0 + left, parent_abs.1 + top);
    // An RTL scroll view's content starts scrolled right by `rtl_scroll_x`, so its local origin
    // sits at `abs.0 - rtl_scroll_x` in document space; passing that as its children's `parent_abs`
    // keeps every descendant's `abs` (and any hoisted out-of-flow descendant at any depth) in
    // unshifted document coordinates, and forces child redelivery whenever `rtl_scroll_x` changes.
    let child_abs = (abs.0 - rtl_scroll_x, abs.1);
    for h in node.hoisted.iter().flat_map(|h| h.iter()) {
        bases.insert(*h, abs);
    }
    // Its children's frames are snapped against its position: they follow when it moves or when
    // an RTL scroll content's overflow shift changes (even if `abs` and `rtl_scroll_x` cancel out).
    let rtl_shift_f32 = rtl_scroll_x as f32;
    let moved = child_abs != node.delivered_abs || rtl_shift_f32 != node.delivered_rtl_scroll_x;
    node.delivered_abs = child_abs;
    node.delivered_rtl_scroll_x = rtl_shift_f32;
    if !deliver {
        if moved || below {
            // SAFETY: as above.
            unsafe { visit_children(n, root, child_abs, bases, moved) };
        }
        return;
    }
    node.frame = snap(
        left,
        top,
        f64::from(layout.size.width),
        f64::from(layout.size.height),
        parent_abs,
        f64::from(node.scale),
        node.measure.is_some(),
    );
    // A text styled by CSS has the size it measured, rounded up to the pixel, wherever it is.
    // By the rule above its size is the difference of its rounded edges, so a text that only
    // moves by a fraction of a pixel gets a size one pixel larger or smaller: nothing to see,
    // but a `UILabel` given another size lays its text out again and redraws it. Where the rule
    // of edges would have given a pixel more, its box is that pixel shorter: seen only on a
    // text with a background or a border of its own. A text no CSS styles keeps Yoga's size.
    if node.measure.is_some() && node.follows_css() && node.scale != 0.0 {
        let scale = f64::from(node.scale);
        node.frame.width = up(f64::from(layout.size.width), scale);
        node.frame.height = up(f64::from(layout.size.height), scale);
    }

    if let Some(sink) = node.sink {
        let mut frame = node.frame;
        if n == root {
            frame.x = 0.0;
            frame.y = 0.0;
        }
        let insets = insets(node);
        let resized = frame.width != node.applied.width || frame.height != node.applied.height;
        if frame != node.applied || insets != node.applied_insets {
            node.applied = frame;
            node.applied_insets = insets;
            // SAFETY: the view gave this callback and context to receive its frame.
            crate::trace::count!(crate::trace::Counter::Frames);
            unsafe { (sink.callback)(sink.context, frame.x, frame.y, frame.width, frame.height) };
        }
        // Paint that waits for the box, paint the view couldn't take before, and a new size.
        // SAFETY: the caller's contract.
        unsafe { crate::css::paint_after_layout(n, resized) };
    }

    // A scroll view's anonymous content takes its frame from the scroll view: it follows it.
    // SAFETY: the caller's contract.
    unsafe { visit_children(n, root, child_abs, bases, moved) };
}

/// The children of a node in `visit`: all of them when `forced`, else the touched ones and a
/// scroll view's anonymous content.
///
/// # Safety
///
/// As [`apply`].
unsafe fn visit_children(
    n: *mut Node,
    root: *mut Node,
    abs: (f64, f64),
    bases: &mut Bases,
    forced: bool,
) {
    // A text's runs have no boxes and no views: nothing to deliver.
    // SAFETY: the caller's contract.
    if node::any_runs() && unsafe { node::at(n) }.css.has_runs() {
        return;
    }
    let mut i = 0;
    // The callbacks may not change the tree; read the list at each step all the same.
    // SAFETY: the caller's contract.
    while let Some(&child) = unsafe { node::at(n) }.children.get(i) {
        // SAFETY: as above.
        let c = unsafe { node::at(child) };
        // Neither has a box of the layout's: they follow their parent.
        let follows = c.css.anonymous || (node::any_flagged() && c.css.contents());
        // SAFETY: as above.
        unsafe { visit(child, root, abs, bases, forced || follows) };
        i += 1;
    }
}

/// A content inset is padding plus border, as the Yoga provider reports it.
pub(crate) fn insets(node: &Node) -> NLInsets {
    let l = &node.layout;
    NLInsets {
        top: l.padding.top + l.border.top,
        right: l.padding.right + l.border.right,
        bottom: l.padding.bottom + l.border.bottom,
        left: l.padding.left + l.border.left,
    }
}

/// Yoga's snapping of one node. `left`/`top` are relative to the parent, `parent_abs` is the
/// parent's unrounded absolute position.
fn snap(
    left: f64,
    top: f64,
    width: f64,
    height: f64,
    parent_abs: (f64, f64),
    scale: f64,
    text: bool,
) -> NLFrame {
    if scale == 0.0 {
        return NLFrame {
            x: left as f32,
            y: top as f32,
            width: width as f32,
            height: height as f32,
        };
    }
    let abs_left = parent_abs.0 + left;
    let abs_top = parent_abs.1 + top;
    let abs_right = abs_left + width;
    let abs_bottom = abs_top + height;
    let fractional = |v: f64| {
        let s = v * scale;
        !inexact_eq(s.round(), s)
    };
    let size = |extent: f64, start: f64, end: f64| {
        if text && !fractional(extent) {
            ((extent * scale).round() / scale) as f32
        } else {
            (round(end, scale, text, false) - round(start, scale, false, text)) as f32
        }
    };
    NLFrame {
        x: round(left, scale, false, text) as f32,
        y: round(top, scale, false, text) as f32,
        width: size(width, abs_left, abs_right),
        height: size(height, abs_top, abs_bottom),
    }
}

/// `extent` rounded up to the pixel grid (as it is when it is on the grid already).
fn up(extent: f64, scale: f64) -> f32 {
    let s = extent * scale;
    let px = if inexact_eq(s.round(), s) {
        s.round()
    } else {
        s.ceil()
    };
    (px / scale) as f32
}

/// Yoga's `inexactEquals` for doubles.
fn inexact_eq(a: f64, b: f64) -> bool {
    (a - b).abs() < 0.0001
}

/// Yoga's `roundValueToPixelGridDouble`, branch for branch (two of them do the same).
#[allow(clippy::if_same_then_else)]
fn round(value: f64, scale: f64, force_ceil: bool, force_floor: bool) -> f64 {
    let mut scaled = value * scale;
    let mut fractional = (scaled - scaled.trunc()).copysign(scaled);
    if fractional < 0.0 {
        fractional += 1.0;
    }
    if inexact_eq(fractional, 0.0) {
        scaled -= fractional;
    } else if inexact_eq(fractional, 1.0) {
        scaled = scaled - fractional + 1.0;
    } else if force_ceil {
        scaled = scaled - fractional + 1.0;
    } else if force_floor {
        scaled -= fractional;
    } else {
        let up = !fractional.is_nan() && (fractional > 0.5 || inexact_eq(fractional, 0.5));
        scaled = scaled - fractional + if up { 1.0 } else { 0.0 };
    }
    if scaled.is_nan() || scale.is_nan() {
        f64::NAN
    } else {
        scaled / scale
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rounding_matches_yoga() {
        assert_eq!(round(2.2, 1.0, false, false), 2.0);
        assert_eq!(round(2.5, 1.0, false, false), 3.0);
        assert_eq!(round(-2.2, 1.0, false, false), -2.0);
        assert_eq!(round(2.2, 1.0, true, false), 3.0);
        assert_eq!(round(2.7, 1.0, false, true), 2.0);
        assert!((round(1.0 / 3.0, 3.0, false, false) - 1.0 / 3.0).abs() < 1e-9);
    }

    #[test]
    fn up_to_the_pixel() {
        assert_eq!(up(16.707, 1.0), 17.0);
        assert_eq!(up(16.707, 3.0), 17.0);
        assert_eq!(up(16.5, 2.0), 16.5);
        assert_eq!(up(16.3, 2.0), 16.5);
        assert_eq!(up(20.0, 3.0), 20.0);
        // A third of a pt at three pixels per pt is one pixel, not two.
        assert_eq!(up(61.0 / 3.0, 3.0), (61.0f64 / 3.0) as f32);
    }

    #[test]
    fn text_is_never_rounded_down() {
        // A 20.33 pt high label at scale 1 is 21 high.
        let f = snap(0.0, 0.0, 100.0, 20.33, (0.0, 0.0), 1.0, true);
        assert_eq!(f.height, 21.0);
        let f = snap(0.0, 0.0, 100.0, 20.33, (0.0, 0.0), 1.0, false);
        assert_eq!(f.height, 20.0);
    }
}
