//! NitroUI's layout provider contract (`packages/nitro-ui-layout/include/NitroLayout/Layout.h`)
//! implemented in Rust. `NLNodeFromHandle` and `NLNullNode` are not here: NitroUI's common
//! `NitroLayout` library defines them.
//!
//! A panic in any of these functions aborts the process: Rust does not unwind out of an
//! `extern "C"` function, and the release profile aborts on panic.
//!
//! Every function takes nodes made by [`NLCreate`] and not yet destroyed, on the thread that
//! owns the tree (NitroUI's UI thread), which is the contract's precondition.

#![allow(non_snake_case, non_upper_case_globals, clippy::missing_safety_doc)]

use std::ffi::{c_int, c_void};
use std::ptr;

use crate::apply;
use crate::layout;
use crate::node::{self, FrameSink, Measure, Node};
use crate::style;

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NLSize {
    pub width: f32,
    pub height: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NLFrame {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl NLFrame {
    pub(crate) const ZERO: NLFrame = NLFrame {
        x: 0.0,
        y: 0.0,
        width: 0.0,
        height: 0.0,
    };
    /// Never equal to a frame: the next layout delivers whatever it computes.
    pub(crate) const UNSET: NLFrame = NLFrame {
        x: 0.0,
        y: 0.0,
        width: f32::NAN,
        height: f32::NAN,
    };
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NLInsets {
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub left: f32,
}

impl NLInsets {
    pub(crate) const ZERO: NLInsets = NLInsets {
        top: 0.0,
        right: 0.0,
        bottom: 0.0,
        left: 0.0,
    };
}

pub type NLMeasureCallback = unsafe extern "C" fn(*mut c_void, f32, c_int, f32, c_int) -> NLSize;
pub type NLFrameCallback = unsafe extern "C" fn(*mut c_void, f32, f32, f32, f32);

pub(crate) const NLMeasureUndefined: c_int = 0;
pub(crate) const NLMeasureExactly: c_int = 1;
pub(crate) const NLMeasureAtMost: c_int = 2;

/// A C enum received as an `int`. Values outside the enum fall back to the first case, so a
/// value C never sends cannot be undefined behaviour here.
macro_rules! c_enum {
    ($name:ident { $($case:ident = $value:literal),+ $(,)? }) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub(crate) enum $name { $($case),+ }

        impl $name {
            fn from_c(v: c_int) -> $name {
                match v {
                    $($value => $name::$case,)+
                    _ => c_enum!(@first $name $($case)+),
                }
            }
        }
    };
    (@first $name:ident $first:ident $($rest:ident)*) => { $name::$first };
}

c_enum!(NLLengthUnit { Point = 0, Percent = 1 });
c_enum!(NLEdge { Left = 0, Right = 1, Top = 2, Bottom = 3 });
c_enum!(NLFlexDirection { Column = 0, Row = 1, RowReverse = 2, ColumnReverse = 3 });
c_enum!(NLFlexWrap { NoWrap = 0, Wrap = 1, WrapReverse = 2 });
c_enum!(NLAlignment { Auto = 0, Stretch = 1, Start = 2, End = 3, Center = 4, Baseline = 5 });
c_enum!(NLJustification {
    Start = 0,
    Center = 1,
    End = 2,
    SpaceBetween = 3,
    SpaceAround = 4,
    SpaceEvenly = 5,
});
c_enum!(NLPositionType { Absolute = 0, Relative = 1, Static = 2 });
c_enum!(NLOverflow { Visible = 0, Hidden = 1, Scroll = 2 });

type NLNodeRef = *mut Node;

/// Changes a node's style and marks it for layout.
unsafe fn restyle(n: NLNodeRef, prop: taffy::LayoutProp) {
    if n.is_null() {
        return;
    }
    // SAFETY: the contract's precondition (module docs).
    let node = unsafe { node::at(n) };
    node.set_prop_style(prop);
    node.set_layout_prop(true);
    // A node CSS reaches has its `layout` prop merged over its CSS style: merge again.
    if node.css.computed.is_some() {
        // SAFETY: as above.
        unsafe { crate::css::mark(n, false) };
    }
    // The node's place-dependent style, and its children's, which depend on this one.
    // `refresh(child)` only reads the parent's `display`, `flex_direction`, and `align_items`,
    // and returns immediately for CSS nodes.
    // SAFETY: as above.
    unsafe {
        node::refresh(n);
        if matches!(
            prop,
            taffy::LayoutProp::Display(_)
                | taffy::LayoutProp::FlexDirection(_)
                | taffy::LayoutProp::AlignItems(_)
        ) && node::at(n).non_css_below > 0
        {
            let len = node::at(n).children.len();
            for i in 0..len {
                let child = node::at(n).children[i];
                node::refresh(child);
            }
        }
        node::mark_dirty(n);
    }
}

fn layout_edge(e: NLEdge) -> taffy::LayoutEdge {
    match e {
        NLEdge::Left => taffy::LayoutEdge::Left,
        NLEdge::Right => taffy::LayoutEdge::Right,
        NLEdge::Top => taffy::LayoutEdge::Top,
        NLEdge::Bottom => taffy::LayoutEdge::Bottom,
    }
}

// ---------------------------------------------------------------------------------------------
// Lifetime, callbacks, results.

#[unsafe(no_mangle)]
pub extern "C" fn NLCreate(pixels_per_point: f32) -> NLNodeRef {
    drain_destroys();
    let owned = Box::into_raw(Box::new(node::Owned {
        node: Node::new(pixels_per_point),
        owner: node::thread_tag(),
    }));
    // `node` is the first field of the `repr(C)` `Owned`: the same address.
    owned.cast::<Node>()
}

/// Nodes `NLDestroy` was called for on another thread than their own, with their owner: NitroUI
/// destroys a view's node in the node's `deinit` (`LayoutNode.swift`, Android `LayoutNode.cpp`),
/// wherever the view is released — with Hermes, often its garbage collector's thread. The
/// engine's state (the tree's indexes, queues, the roots it lays out again) is the owner thread's:
/// only that thread may forget and free a node, at its next call into the engine, before any
/// code that calls a view back (measure, frame, paint, motion) runs.
static PENDING: std::sync::Mutex<Vec<(usize, usize)>> = std::sync::Mutex::new(Vec::new());
static ANY_PENDING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Frees the nodes of this thread that were destroyed elsewhere; returns their addresses (a caller
/// holding one of them must not use it). At the call site, one atomic load when there are none;
/// the rest is cold and out of line. Measured with nuc-bench: with
/// `codegen-units = 1` the engine is as fast as without this queue (57 of 57 operations the same);
/// with 16 codegen units the code around it ended up partitioned so that Taffy's leaf layout was no
/// longer inlined into `compute_node` (2–9 % slower), whatever the queue's own shape.
#[inline]
pub(crate) fn drain_destroys() -> Vec<usize> {
    if !ANY_PENDING.load(std::sync::atomic::Ordering::Acquire) {
        return Vec::new();
    }
    drain_pending()
}

/// Whether `n` was passed to [`NLDestroy`] on another thread and is waiting to be freed on its
/// owner thread. Does not free anything, so it is safe to call while walking node lists.
#[inline]
pub(crate) fn is_pending_destroy(n: *mut Node) -> bool {
    if !ANY_PENDING.load(std::sync::atomic::Ordering::Acquire) {
        return false;
    }
    is_pending_destroy_slow(n as usize)
}

#[cold]
#[inline(never)]
fn is_pending_destroy_slow(addr: usize) -> bool {
    let pending = PENDING.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    pending.iter().any(|&(_, a)| a == addr)
}

#[cold]
#[inline(never)]
fn drain_pending() -> Vec<usize> {
    use std::sync::atomic::Ordering;
    let me = node::thread_tag();
    let mine: Vec<usize> = {
        let mut pending = PENDING.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let (mine, rest): (Vec<_>, Vec<_>) = pending.drain(..).partition(|(owner, _)| *owner == me);
        *pending = rest;
        ANY_PENDING.store(!pending.is_empty(), Ordering::Release);
        mine.into_iter().map(|(_, n)| n).collect()
    };
    for &n in &mine {
        // SAFETY: a node of this thread, destroyed once (the contract), not freed before.
        unsafe { destroy_now(n as NLNodeRef) };
    }
    mine
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn NLDestroy(n: NLNodeRef) {
    if n.is_null() {
        return;
    }
    // SAFETY: a live node made by `NLCreate`.
    let owner = unsafe { node::Owned::owner_of(n) };
    if owner != node::thread_tag() {
        let mut pending = PENDING.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        pending.push((owner, n as usize));
        ANY_PENDING.store(true, std::sync::atomic::Ordering::Release);
        return;
    }
    // What was destroyed elsewhere goes first: a child waiting there is still linked to `n`.
    drain_destroys();
    // SAFETY: the contract's precondition.
    unsafe { destroy_now(n) };
}

/// Forgets and frees a node of this thread.
///
/// # Safety
///
/// `n` is live, made on this thread, and freed once.
unsafe fn destroy_now(n: NLNodeRef) {
    // SAFETY: the contract's precondition.
    unsafe {
        node::detach(n);
        let mut detached_non_css = 0u32;
        for child in std::mem::take(&mut node::at(n).children) {
            let c = node::at(child);
            if !c.parent.is_null() {
                c.parent = ptr::null_mut();
                if c.counted_non_css() {
                    c.set_counted_non_css(false);
                    detached_non_css += 1;
                }
            }
        }
        if detached_non_css != 0 {
            node::dec_non_css_attached_by(detached_non_css);
        }
        crate::css::forget(n);
        drop(Box::from_raw(n.cast::<node::Owned>()));
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn NLSetScale(n: NLNodeRef, pixels_per_point: f32) {
    if n.is_null() {
        return;
    }
    // SAFETY: the contract's precondition.
    let node = unsafe { node::at(n) };
    if node.scale != pixels_per_point {
        node.scale = pixels_per_point;
        // Its frame snaps to a new grid even with the same layout.
        node.delivered_abs = (f64::NAN, f64::NAN);
        // SAFETY: as above.
        unsafe {
            node::mark_dirty(n);
            node::touch(n);
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn NLSetMeasureCallback(
    n: NLNodeRef,
    context: *mut c_void,
    callback: Option<NLMeasureCallback>,
) {
    if n.is_null() {
        return;
    }
    // SAFETY: the contract's precondition.
    unsafe { node::at(n) }
        .set_measure_callback(callback.map(|callback| Measure { callback, context }));
    // SAFETY: as above.
    unsafe { node::mark_dirty(n) };
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn NLSetFrameCallback(
    n: NLNodeRef,
    context: *mut c_void,
    callback: Option<NLFrameCallback>,
) {
    if n.is_null() {
        return;
    }
    // SAFETY: the contract's precondition.
    let node = unsafe { node::at(n) };
    let sink = callback.map(|callback| FrameSink { callback, context });
    let same = match (node.sink, sink) {
        (Some(a), Some(b)) => a.context == b.context && ptr::fn_addr_eq(a.callback, b.callback),
        (None, None) => true,
        _ => false,
    };
    if same {
        return;
    }
    node.sink = sink;
    // A new owner gets the frame at the next layout, whether or not it changes.
    node.applied = NLFrame::UNSET;
    // SAFETY: as above.
    unsafe { node::touch(n) };
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn NLMarkDirty(n: NLNodeRef) {
    if n.is_null() {
        return;
    }
    // SAFETY: the contract's precondition.
    unsafe {
        node::mark_dirty(n);
        crate::css::text_dirtied(n);
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn NLIsDirty(n: NLNodeRef) -> bool {
    // SAFETY: the contract's precondition.
    !n.is_null() && unsafe { node::at(n) }.dirty()
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn NLGetInsets(n: NLNodeRef) -> NLInsets {
    if n.is_null() {
        return NLInsets::ZERO;
    }
    // SAFETY: the contract's precondition.
    apply::insets(unsafe { node::at(n) })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn NLGetFrame(n: NLNodeRef) -> NLFrame {
    if n.is_null() {
        return NLFrame::ZERO;
    }
    // SAFETY: the contract's precondition.
    unsafe { node::at(n) }.frame
}

// ---------------------------------------------------------------------------------------------
// The tree.

#[unsafe(no_mangle)]
pub unsafe extern "C" fn NLParent(n: NLNodeRef) -> NLNodeRef {
    if n.is_null() {
        return ptr::null_mut();
    }
    // SAFETY: the contract's precondition.
    unsafe { node::at(n) }.parent
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn NLFirstChild(n: NLNodeRef) -> NLNodeRef {
    if n.is_null() {
        return ptr::null_mut();
    }
    // SAFETY: the contract's precondition.
    unsafe { node::at(n) }
        .children
        .first()
        .copied()
        .unwrap_or(ptr::null_mut())
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn NLNextSibling(n: NLNodeRef) -> NLNodeRef {
    if n.is_null() {
        return ptr::null_mut();
    }
    // SAFETY: the contract's precondition.
    let parent = unsafe { node::at(n) }.parent;
    if parent.is_null() {
        return ptr::null_mut();
    }
    // SAFETY: as above.
    let siblings = &unsafe { node::at(parent) }.children;
    unsafe { node::find_child_index(siblings, n) }
        .and_then(|i| siblings.get(i + 1).copied())
        .unwrap_or(ptr::null_mut())
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn NLChildCount(n: NLNodeRef) -> usize {
    if n.is_null() {
        return 0;
    }
    // SAFETY: the contract's precondition.
    unsafe { node::at(n) }.children.len()
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn NLAppendChild(parent: NLNodeRef, child: NLNodeRef) {
    if parent.is_null() || child.is_null() || parent == child {
        return;
    }
    // SAFETY: the contract's precondition.
    let p = unsafe { node::at(parent) };
    if p.children.last() == Some(&child) {
        return;
    }
    // `insert` detaches `child` from its previous parent and clamps `usize::MAX` to the end.
    // SAFETY: as above.
    unsafe { node::insert(parent, child, usize::MAX) };
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn NLInsertBefore(parent: NLNodeRef, child: NLNodeRef, before: NLNodeRef) {
    if parent.is_null() || child.is_null() || before.is_null() || child == before {
        return;
    }
    // SAFETY: the contract's precondition.
    if unsafe { node::at(before) }.parent != parent {
        // The reference node must belong to this parent; the Yoga provider ignores the call.
        return;
    }
    // SAFETY: as above.
    if unsafe { node::at(child) }.parent == parent && unsafe { NLNextSibling(child) } == before {
        return;
    }
    // SAFETY: as above.
    unsafe { node::detach(child) };
    // SAFETY: as above.
    let index = unsafe { node::find_child_index(&node::at(parent).children, before) }.unwrap_or(0);
    // SAFETY: as above.
    unsafe { node::insert(parent, child, index) };
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn NLRemoveChild(parent: NLNodeRef, child: NLNodeRef) {
    if parent.is_null() || child.is_null() {
        return;
    }
    // SAFETY: the contract's precondition.
    if unsafe { node::at(child) }.parent == parent {
        // SAFETY: as above.
        unsafe { node::detach(child) };
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn NLSolve(root: NLNodeRef, width: f32, height: f32) {
    if root.is_null() {
        return;
    }
    crate::trace::span!(crate::trace::Phase::Solve);
    crate::trace::count!(crate::trace::Counter::Solves);
    // SAFETY: the contract's precondition, for the whole tree under `root`.
    unsafe { layout::solve(root, width, height) };
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn NLApplyLayout(root: NLNodeRef) {
    if root.is_null() {
        return;
    }
    crate::trace::span!(crate::trace::Phase::Apply);
    // SAFETY: the contract's precondition, for the whole tree under `root`.
    unsafe { apply::apply(root) };
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn NLLayoutIfNeeded(n: NLNodeRef) {
    if !n.is_null() {
        // SAFETY: the contract's precondition, for the tree containing n.
        unsafe { crate::css::relayout_root_of(n, true) };
    }
}

// ---------------------------------------------------------------------------------------------
// Style setters: NitroUI's `layout` prop, one property at a time.

#[unsafe(no_mangle)]
pub unsafe extern "C" fn NLSetWidth(n: NLNodeRef, value: f32, unit: c_int) {
    let unit = NLLengthUnit::from_c(unit);
    // SAFETY: the contract's precondition.
    unsafe { restyle(n, taffy::LayoutProp::Width(style::dimension(value, unit))) };
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn NLSetHeight(n: NLNodeRef, value: f32, unit: c_int) {
    let unit = NLLengthUnit::from_c(unit);
    // SAFETY: the contract's precondition.
    unsafe { restyle(n, taffy::LayoutProp::Height(style::dimension(value, unit))) };
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn NLSetAspectRatio(n: NLNodeRef, ratio: f32) {
    let ratio = (ratio.is_finite() && ratio > 0.0).then_some(ratio);
    // SAFETY: the contract's precondition.
    unsafe { restyle(n, taffy::LayoutProp::AspectRatio(ratio)) };
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn NLSetMinWidth(n: NLNodeRef, value: f32, unit: c_int) {
    let unit = NLLengthUnit::from_c(unit);
    // SAFETY: the contract's precondition.
    unsafe {
        restyle(
            n,
            taffy::LayoutProp::MinWidth(style::min_dimension(value, unit)),
        )
    };
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn NLSetMaxWidth(n: NLNodeRef, value: f32, unit: c_int) {
    let unit = NLLengthUnit::from_c(unit);
    // SAFETY: the contract's precondition.
    unsafe {
        restyle(
            n,
            taffy::LayoutProp::MaxWidth(style::length_auto(value, unit)),
        )
    };
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn NLSetMinHeight(n: NLNodeRef, value: f32, unit: c_int) {
    let unit = NLLengthUnit::from_c(unit);
    // SAFETY: the contract's precondition.
    unsafe {
        restyle(
            n,
            taffy::LayoutProp::MinHeight(style::min_dimension(value, unit)),
        )
    };
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn NLSetMaxHeight(n: NLNodeRef, value: f32, unit: c_int) {
    let unit = NLLengthUnit::from_c(unit);
    // SAFETY: the contract's precondition.
    unsafe {
        restyle(
            n,
            taffy::LayoutProp::MaxHeight(style::length_auto(value, unit)),
        )
    };
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn NLSetFlexGrow(n: NLNodeRef, value: f32) {
    // SAFETY: the contract's precondition.
    unsafe { restyle(n, taffy::LayoutProp::FlexGrow(style::factor(value))) };
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn NLSetFlexShrink(n: NLNodeRef, value: f32) {
    // SAFETY: the contract's precondition.
    unsafe { restyle(n, taffy::LayoutProp::FlexShrink(style::factor(value))) };
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn NLSetFlexBasis(n: NLNodeRef, points: f32) {
    // SAFETY: the contract's precondition.
    unsafe {
        restyle(
            n,
            taffy::LayoutProp::FlexBasis(style::dimension(points, NLLengthUnit::Point)),
        )
    };
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn NLSetFlexDirection(n: NLNodeRef, direction: c_int) {
    let d = style::direction(NLFlexDirection::from_c(direction));
    // SAFETY: the contract's precondition.
    unsafe { restyle(n, taffy::LayoutProp::FlexDirection(d)) };
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn NLSetFlexWrap(n: NLNodeRef, wrap: c_int) {
    let w = style::wrap(NLFlexWrap::from_c(wrap));
    // SAFETY: the contract's precondition.
    unsafe { restyle(n, taffy::LayoutProp::FlexWrap(w)) };
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn NLSetRowGap(n: NLNodeRef, value: f32, unit: c_int) {
    let unit = NLLengthUnit::from_c(unit);
    // SAFETY: the contract's precondition.
    unsafe { restyle(n, taffy::LayoutProp::RowGap(style::length(value, unit))) };
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn NLSetColumnGap(n: NLNodeRef, value: f32, unit: c_int) {
    let unit = NLLengthUnit::from_c(unit);
    // SAFETY: the contract's precondition.
    unsafe { restyle(n, taffy::LayoutProp::ColumnGap(style::length(value, unit))) };
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn NLSetJustifyContent(n: NLNodeRef, justification: c_int) {
    let j = style::justify(NLJustification::from_c(justification));
    // SAFETY: the contract's precondition.
    unsafe { restyle(n, taffy::LayoutProp::JustifyContent(j)) };
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn NLSetAlignItems(n: NLNodeRef, alignment: c_int) {
    let a = style::align(NLAlignment::from_c(alignment)).unwrap_or(taffy::AlignItems::STRETCH);
    // SAFETY: the contract's precondition.
    unsafe { restyle(n, taffy::LayoutProp::AlignItems(a)) };
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn NLSetAlignSelf(n: NLNodeRef, alignment: c_int) {
    let a = style::align(NLAlignment::from_c(alignment));
    // SAFETY: the contract's precondition.
    unsafe { restyle(n, taffy::LayoutProp::AlignSelf(a)) };
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn NLSetPositionType(n: NLNodeRef, position: c_int) {
    let p = style::position(NLPositionType::from_c(position));
    // SAFETY: the contract's precondition.
    unsafe { restyle(n, taffy::LayoutProp::Position(p)) };
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn NLSetHidden(n: NLNodeRef, hidden: bool) {
    let d = if hidden {
        taffy::Display::None
    } else {
        taffy::Display::Flex
    };
    // SAFETY: the contract's precondition.
    unsafe { restyle(n, taffy::LayoutProp::Display(d)) };
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn NLSetOverflow(n: NLNodeRef, value: c_int) {
    let o = style::overflow(NLOverflow::from_c(value));
    // SAFETY: the contract's precondition.
    unsafe { restyle(n, taffy::LayoutProp::Overflow(o)) };
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn NLSetInset(n: NLNodeRef, e: c_int, value: f32, unit: c_int) {
    let (e, unit) = (NLEdge::from_c(e), NLLengthUnit::from_c(unit));
    // SAFETY: the contract's precondition.
    unsafe {
        restyle(
            n,
            taffy::LayoutProp::Inset(layout_edge(e), style::length_auto(value, unit)),
        )
    };
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn NLSetMargin(n: NLNodeRef, e: c_int, value: f32, unit: c_int) {
    let (e, unit) = (NLEdge::from_c(e), NLLengthUnit::from_c(unit));
    // SAFETY: the contract's precondition.
    unsafe {
        restyle(
            n,
            taffy::LayoutProp::Margin(layout_edge(e), style::length_auto(value, unit)),
        )
    };
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn NLSetPadding(n: NLNodeRef, e: c_int, value: f32, unit: c_int) {
    let (e, unit) = (NLEdge::from_c(e), NLLengthUnit::from_c(unit));
    // SAFETY: the contract's precondition.
    unsafe {
        restyle(
            n,
            taffy::LayoutProp::Padding(layout_edge(e), style::length(value, unit)),
        )
    };
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn NLSetBorder(n: NLNodeRef, e: c_int, points: f32) {
    let e = NLEdge::from_c(e);
    let width = if points.is_finite() {
        points.max(0.0)
    } else {
        0.0
    };
    // SAFETY: the contract's precondition.
    unsafe {
        restyle(
            n,
            taffy::LayoutProp::Border(layout_edge(e), taffy::LengthPercentage::length(width)),
        )
    };
}

/// Test-only hook to disable speculative indefinite-height layout and semantic cache hits
/// on the current thread so reference solves run over an identical DOM.
#[doc(hidden)]
pub fn set_speculative_disabled_for_test(disabled: bool) {
    layout::set_speculative_disabled(disabled);
}
