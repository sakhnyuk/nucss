//! The order of a parent's views (`src/stacking.rs`): CSS's stacking order, one level at a time, sent to the
//! painter as each child's rank (`-nuc-stack`) where the children are out of tree order.

use std::cell::RefCell;
use std::ffi::{c_int, c_void};

use css_paint::StyleValue;
use css_schema::StyleProp;
use nucss_engine::Node;
use nucss_engine::css_ffi::*;
use nucss_engine::ffi::*;

const VIEW: u16 = 1;

type Batch = (usize, Vec<(StyleProp, StyleValue)>);

thread_local! {
    static PAINTED: RefCell<Vec<Batch>> = const { RefCell::new(Vec::new()) };
}

unsafe extern "C" fn paint(owner: *mut c_void, bytes: *const u8, len: usize) {
    let records = css_paint::decode(unsafe { std::slice::from_raw_parts(bytes, len) }).unwrap();
    PAINTED.with(|p| p.borrow_mut().push((owner as usize, records)));
}

unsafe extern "C" fn resized(_: *mut c_void) {}
unsafe extern "C" fn text_changed(_: *mut c_void) {}
unsafe extern "C" fn on_frame(_: *mut c_void, _: f32, _: f32, _: f32, _: f32) {}

fn setup(css: &str) {
    nuc_set_painter(Some(paint), Some(resized), Some(text_changed));
    let compiled = css_compiler::compile(&[("app.css", css)]).unwrap_or_else(|e| panic!("{e:?}"));
    let bytes = postcard::to_allocvec(&compiled.sheet).unwrap();
    assert_eq!(unsafe { nuc_set_stylesheet(bytes.as_ptr(), bytes.len()) }, 0);
    take();
}

fn node(class: &str, owner: usize) -> *mut Node {
    let n = NLCreate(1.0);
    unsafe {
        nuc_node_set_element(n, VIEW);
        nuc_node_set_class_name(n, class.as_ptr().cast(), class.len());
        NLSetFrameCallback(n, owner as *mut c_void, Some(on_frame));
    }
    n
}

fn set_class(n: *mut Node, class: &str) {
    unsafe { nuc_node_set_class_name(n, class.as_ptr().cast(), class.len()) };
}

/// A root with children of these classes, owners 1, 2, …, laid out.
fn tree(root_class: &str, classes: &[&str]) -> (*mut Node, Vec<*mut Node>) {
    let root = node(root_class, 100);
    let kids: Vec<*mut Node> = classes.iter().enumerate().map(|(i, c)| node(c, i + 1)).collect();
    for k in &kids {
        unsafe { NLAppendChild(root, *k) };
    }
    solve(root);
    (root, kids)
}

fn solve(root: *mut Node) {
    unsafe {
        NLSolve(root, 300.0, 300.0);
        NLApplyLayout(root);
    }
}

fn take() -> Vec<Batch> {
    PAINTED.with(|p| std::mem::take(&mut *p.borrow_mut()))
}

/// The `-nuc-stack` values sent since the last call, by owner, in owner order.
fn ranks() -> Vec<(usize, StyleValue)> {
    let mut out: Vec<(usize, StyleValue)> = take()
        .into_iter()
        .flat_map(|(o, r)| r.into_iter().filter(|(p, _)| *p == StyleProp::Stack).map(move |(_, v)| (o, v)))
        .collect();
    out.sort_by_key(|(o, _)| *o);
    out
}

fn int(owners_ranks: &[(usize, i32)]) -> Vec<(usize, StyleValue)> {
    owners_ranks.iter().map(|(o, r)| (*o, StyleValue::Int(*r))).collect()
}

#[test]
fn children_in_tree_order_get_nothing() {
    // A root without a class lays out as NitroUI does (a flex container): its children are items.
    setup(".p { position: relative } .s { height: 10px }");
    let _ = tree("", &["s", "s", "p", "p"]);
    assert_eq!(ranks(), vec![]);
}

#[test]
fn a_positioned_box_paints_above_later_static_siblings() {
    // CSS 2 Appendix E: positioned descendants (z-index auto) paint after in-flow blocks.
    setup(".a { position: absolute; inset: 0 } .s { height: 10px }");
    let _ = tree("", &["a", "s", "s"]);
    assert_eq!(ranks(), int(&[(1, 2), (2, 0), (3, 1)]));
}

#[test]
fn the_four_groups_and_z_index_values() {
    setup(
        ".r { position: relative } .z3 { position: relative; z-index: 3 } .zm { position: relative; z-index: -1 }
         .z0 { position: relative; z-index: 0 } .s { height: 10px }",
    );
    // z3, static, z-1, relative auto, z0, z3 again (tree order among equals).
    let _ = tree("", &["z3", "s", "zm", "r", "z0", "z3"]);
    assert_eq!(ranks(), int(&[(1, 4), (2, 1), (3, 0), (4, 2), (5, 3), (6, 5)]));
}

#[test]
fn z_index_on_a_static_block_does_nothing_on_a_flex_item_it_does() {
    setup(".z { z-index: 5 } .s { height: 10px } .flex { display: flex } .block { display: block }");
    let _ = tree("block", &["z", "s"]);
    assert_eq!(ranks(), vec![]);
    let _ = tree("flex", &["z", "s"]);
    assert_eq!(ranks(), int(&[(1, 1), (2, 0)]));
}

#[test]
fn order_is_the_paint_order_of_items() {
    // CSS Flexbox §5.4: `order` orders painting too.
    setup(".flex { display: flex } .late { order: 2 } .early { order: 1 }");
    let _ = tree("flex", &["late", "early"]);
    assert_eq!(ranks(), int(&[(1, 1), (2, 0)]));
}

#[test]
fn a_parent_out_of_order_once_ranks_every_child_it_gets() {
    setup(".a { position: absolute; inset: 0 } .s { height: 10px }");
    let (root, _) = tree("", &["a", "s"]);
    assert_eq!(ranks(), int(&[(1, 1), (2, 0)]));
    // A static child appended: in flow, it goes under the absolute one.
    let x = node("s", 3);
    unsafe { NLAppendChild(root, x) };
    solve(root);
    assert_eq!(ranks(), int(&[(1, 2), (3, 1)]));
    // Taken out: its rank is reset; the absolute one goes down again.
    unsafe { NLRemoveChild(root, x) };
    solve(root);
    assert_eq!(ranks(), vec![(1, StyleValue::Int(1)), (3, StyleValue::Null)]);
}

#[test]
fn a_new_z_index_orders_again() {
    setup(".r { position: relative } .top { position: relative; z-index: 1 }");
    let (root, kids) = tree("", &["r", "r"]);
    assert_eq!(ranks(), vec![]);
    set_class(kids[0], "top");
    solve(root);
    assert_eq!(ranks(), int(&[(1, 1), (2, 0)]));
    // Back to tree order: the ranks follow (the parent keeps sending them).
    set_class(kids[0], "r");
    solve(root);
    assert_eq!(ranks(), int(&[(1, 0), (2, 1)]));
}

#[test]
fn z_index_inherit_takes_the_parents() {
    setup(".p { position: relative; z-index: 4 } .i { position: relative; z-index: inherit } .r { position: relative; z-index: 1 }");
    let root = node("", 100);
    let p = node("p", 1);
    let i = node("i", 2);
    let r = node("r", 3);
    unsafe {
        NLAppendChild(root, p);
        NLAppendChild(p, i);
        NLAppendChild(p, r);
    }
    solve(root);
    // `.i` has z-index 4 inside `.p`: above `.r`.
    assert_eq!(ranks(), int(&[(2, 1), (3, 0)]));
}

/// The `-nuc-hit` values sent since the last call, by owner.
fn hits() -> Vec<(usize, StyleValue)> {
    let mut out: Vec<(usize, StyleValue)> = take()
        .into_iter()
        .flat_map(|(o, r)| r.into_iter().filter(|(p, _)| *p == StyleProp::Hit).map(move |(_, v)| (o, v)))
        .collect();
    out.sort_by_key(|(o, _)| *o);
    out
}

#[test]
fn pointer_events_none_on_a_subtree_switches_it_off_whole() {
    setup(".none { pointer-events: none } .x { height: 10px }");
    let root = node("", 100);
    let p = node("none", 1);
    let c = node("x", 2);
    unsafe {
        NLAppendChild(root, p);
        NLAppendChild(p, c);
    }
    solve(root);
    // The child inherits `none`: nothing below `.none` is a target.
    assert_eq!(hits(), int(&[(1, 3), (2, 3)]));
}

#[test]
fn an_auto_child_keeps_its_parent_off_but_not_its_subtree() {
    setup(".none { pointer-events: none } .auto { pointer-events: auto } .x { height: 10px }");
    let root = node("", 100);
    let p = node("none", 1);
    let a = node("auto", 2);
    let x = node("x", 3);
    unsafe {
        NLAppendChild(root, p);
        NLAppendChild(p, a);
        NLAppendChild(p, x);
    }
    solve(root);
    assert_eq!(hits(), int(&[(1, 1), (3, 3)]));
    // The auto child goes: the parent's subtree is off whole.
    unsafe { NLRemoveChild(p, a) };
    solve(root);
    assert_eq!(hits(), int(&[(1, 3)]));
    // Back, and the parent's own value changes: both follow.
    unsafe { NLAppendChild(p, a) };
    solve(root);
    assert_eq!(hits(), int(&[(1, 1)]));
    set_class(p, "x");
    solve(root);
    assert_eq!(hits(), vec![(1, StyleValue::Null), (3, StyleValue::Null)]);
}

#[test]
fn visibility_hidden_is_no_target_and_a_visible_child_is() {
    setup(".h { visibility: hidden } .v { visibility: visible } .c { visibility: collapse }");
    let root = node("", 100);
    let h = node("h", 1);
    let v = node("v", 2);
    let c = node("c", 3);
    unsafe {
        NLAppendChild(root, h);
        NLAppendChild(h, v);
        NLAppendChild(root, c);
    }
    solve(root);
    assert_eq!(hits(), int(&[(1, 1), (3, 3)]));
}
