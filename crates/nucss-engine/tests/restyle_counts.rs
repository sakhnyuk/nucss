//! How many nodes a change restyles (the trace's `Restyled` counter): a state, a class or an attribute read on
//! another node restyles the nodes that can be the rule's subject, not every subtree around it.
//! `cargo test -p nucss-engine --features trace --test restyle_counts`.
#![cfg(feature = "trace")]

use nucss_engine::Node;
use nucss_engine::css_ffi::*;
use nucss_engine::ffi::*;
use nucss_engine::trace::{self, Counter};

const VIEW: u16 = 1;
const PRESSED: u8 = 1;

fn load(css: &str) {
    let compiled = css_compiler::compile(&[("app.css", css)]).unwrap_or_else(|e| panic!("{e:?}"));
    let bytes = postcard::to_allocvec(&compiled.sheet).unwrap();
    assert_eq!(unsafe { nuc_set_stylesheet(bytes.as_ptr(), bytes.len()) }, 0);
}

fn view(class: &str) -> *mut Node {
    let n = NLCreate(1.0);
    unsafe {
        nuc_node_set_element(n, VIEW);
        nuc_node_set_class_name(n, class.as_ptr().cast(), class.len());
    }
    n
}

fn solve(root: *mut Node) {
    unsafe {
        NLSolve(root, 400.0, 4000.0);
        NLApplyLayout(root);
    }
}

/// A list of `cards` cards, each `.card` (with `extra` classes) holding a `.meter` and three `.label`s.
fn list(cards: usize, extra: &str) -> (*mut Node, Vec<*mut Node>, Vec<*mut Node>) {
    let root = view("list");
    let mut out = Vec::new();
    let mut meters = Vec::new();
    for _ in 0..cards {
        let card = view(&format!("card {extra}"));
        let meter = view("meter");
        meters.push(meter);
        unsafe {
            NLAppendChild(card, meter);
            for _ in 0..3 {
                NLAppendChild(card, view("label"));
            }
            NLAppendChild(root, card);
        }
        out.push(card);
    }
    (root, out, meters)
}

fn restyled(root: *mut Node, change: impl FnOnce()) -> u64 {
    solve(root);
    trace::take();
    change();
    solve(root);
    trace::take().counter(Counter::Restyled)
}

#[test]
fn a_press_with_an_ancestor_state_rule_restyles_the_subjects_below() {
    load(".meter { width: 10px; height: 2px; } .group:active .meter { width: 100%; } .item:active ~ .item { margin-top: 4px; }");
    let (root, cards, _) = list(100, "group");
    // The pressed card and its one `.meter`: not the other 99 cards and their 495 nodes.
    assert_eq!(restyled(root, || unsafe { nuc_node_set_states(cards[10], PRESSED) }), 2);
    // A card that is no `.group` / `.item`: itself.
    let (root, cards, _) = list(100, "");
    assert_eq!(restyled(root, || unsafe { nuc_node_set_states(cards[10], PRESSED) }), 1);
}

#[test]
fn a_press_with_a_sibling_state_rule_restyles_the_later_siblings_that_can_be_the_subject() {
    load(".item:active ~ .item { margin-top: 4px; } .item:active + .item .label { width: 3px; }");
    let (root, cards, _) = list(100, "item");
    // Itself, the 89 cards after it, and the next card's 3 labels.
    assert_eq!(restyled(root, || unsafe { nuc_node_set_states(cards[10], PRESSED) }), 1 + 89 + 3);
}

#[test]
fn tailwinds_group_variant_restyles_the_marked_descendants() {
    // `group-active:w-full` and `group-data-[state=open]:w-full` as Tailwind 4 writes them.
    load(".meter { width: 10px; height: 2px; }\n.u:is(:where(.group):active *) { width: 100%; }\n.u:is(:where(.group)[data-state=open] *) { height: 5px; }");
    let (root, cards, meters) = list(50, "group");
    for m in &meters {
        let c = "meter u";
        unsafe { nuc_node_set_class_name(*m, c.as_ptr().cast(), c.len()) };
    }
    assert_eq!(restyled(root, || unsafe { nuc_node_set_states(cards[3], PRESSED) }), 2);
    let (name, value) = ("data-state", "open");
    assert_eq!(
        restyled(root, || unsafe {
            nuc_node_set_attribute(cards[3], name.as_ptr().cast(), name.len(), value.as_ptr().cast(), value.len())
        }),
        2
    );
}

#[test]
fn a_class_read_on_an_ancestor_restyles_the_subjects_below() {
    load(".open .meter { width: 30px; } .meter { height: 1px; }");
    let (root, cards, _) = list(100, "");
    let c = "card open";
    assert_eq!(
        restyled(root, || unsafe { nuc_node_set_class_name(cards[7], c.as_ptr().cast(), c.len()) }),
        2
    );
}

/// `calc-size()` costs nothing where no rule uses it: a tree without one is laid out once per solve, as before
/// `calc-size()` existed (a `calc()` included). Only a tree with a `calc-size()` is measured, and laid out again when
/// a measured size moved.
#[test]
fn a_tree_without_calc_size_is_laid_out_once_per_solve() {
    let passes = |root: *mut Node| {
        trace::take();
        solve(root);
        trace::take().counter(Counter::LayoutPasses)
    };
    load(".list { display: flex; flex-direction: column; } .meter { width: calc(50% - 4px); height: 2px; } \
          .label { height: 20px; } .tall { height: 30px; }");
    let (root, _, meters) = list(20, "");
    assert_eq!(passes(root), 1);
    // A class change that moves a box: one pass.
    let class = "meter tall";
    unsafe { nuc_node_set_class_name(meters[3], class.as_ptr().cast(), class.len()) };
    assert_eq!(passes(root), 1);

    // With a `calc-size()`: measured before the layout, laid out once more only when a measured size moved (here
    // the heights don't follow the width: once); the card is its content's height (3 labels) plus 4.
    load(".list { display: flex; flex-direction: column; } .card { height: calc-size(auto, size + 4px); } \
          .label { height: 20px; } .tall { height: 30px; }");
    let (root, cards, _) = list(20, "");
    assert_eq!(passes(root), 1);
    assert_eq!(unsafe { NLGetFrame(cards[0]) }.height, 64.0);
    let class = "card tall";
    unsafe { nuc_node_set_class_name(cards[3], class.as_ptr().cast(), class.len()) };
    assert_eq!(passes(root), 1);
}
