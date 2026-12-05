//! The engine's trace points (`--features trace`, src/trace.rs) on a small list of cards: which
//! phases a first layout goes through, and counters whose values are known from the tree.
//! `cargo test -p nucss-engine --features trace --test trace`.
#![cfg(feature = "trace")]

use std::ffi::{c_int, c_void};

use nucss_engine::Node;
use nucss_engine::css_ffi::*;
use nucss_engine::ffi::*;
use nucss_engine::trace::{self, Counter, Kind, PerNode, Phase};

const VIEW: u16 = 1;
const TEXT: u16 = 2;
const CARDS: usize = 30;

const CSS: &str = "
.list { display: flex; flex-direction: column; gap: 8px; padding: 12px; }
.card { display: flex; flex-direction: row; align-items: center; padding: 12px; gap: 10px; background-color: #eee; }
.avatar { width: 40px; height: 40px; flex-shrink: 0; }
.col { display: flex; flex-direction: column; flex: 1; min-width: 0; }
.grid { display: grid; grid-template-columns: 1fr 1fr; }
.block { display: block; }
.selected { padding: 20px; }
";

unsafe extern "C" fn text(_: *mut c_void, w: f32, wm: c_int, _h: f32, _hm: c_int) -> NLSize {
    let natural = 180.0;
    let width = match wm {
        1 => w,
        2 => f32::min(natural, w),
        _ => natural,
    };
    NLSize {
        width,
        height: (natural / width.max(1.0)).ceil() * 20.0,
    }
}

unsafe extern "C" fn sink(_: *mut c_void, _: f32, _: f32, _: f32, _: f32) {}

fn node(element: u16, class: &str) -> *mut Node {
    let n = NLCreate(1.0);
    unsafe {
        NLSetFrameCallback(n, std::ptr::null_mut(), Some(sink));
        nuc_node_set_element(n, element);
        nuc_node_set_class_name(n, class.as_ptr().cast(), class.len());
    }
    n
}

fn load(css: &str) {
    let compiled = css_compiler::compile(&[("app.css", css)]).unwrap_or_else(|e| panic!("{e:?}"));
    let bytes = postcard::to_allocvec(&compiled.sheet).unwrap();
    assert_eq!(
        unsafe { nuc_set_stylesheet(bytes.as_ptr(), bytes.len()) },
        0
    );
}

/// A root, a list of cards (avatar, a column with a text), a grid and a block with a view each.
/// Returns the root, the cards and the number of nodes.
fn tree() -> (*mut Node, Vec<*mut Node>, usize) {
    let root = node(VIEW, "root");
    let list = node(VIEW, "list");
    let grid = node(VIEW, "grid");
    let block = node(VIEW, "block");
    let mut count = 4;
    unsafe {
        NLAppendChild(root, list);
        NLAppendChild(root, grid);
        NLAppendChild(root, block);
        for parent in [grid, block] {
            NLAppendChild(parent, node(VIEW, "cell"));
            count += 1;
        }
    }
    let cards = (0..CARDS)
        .map(|_| {
            let card = node(VIEW, "card");
            let avatar = node(VIEW, "avatar");
            let col = node(VIEW, "col");
            let title = node(TEXT, "title");
            unsafe {
                NLSetMeasureCallback(title, std::ptr::null_mut(), Some(text));
                NLAppendChild(card, avatar);
                NLAppendChild(card, col);
                NLAppendChild(col, title);
                NLAppendChild(list, card);
            }
            card
        })
        .collect();
    (root, cards, count + CARDS * 4)
}

fn solve(root: *mut Node) {
    unsafe {
        NLSolve(root, 390.0, 844.0);
        NLApplyLayout(root);
    }
}

#[test]
fn a_first_layout_goes_through_every_stage() {
    load(CSS);
    let (root, _, nodes) = tree();
    trace::take();
    solve(root);
    let r = trace::take();
    for p in [
        Phase::Solve,
        Phase::Restyle,
        Phase::Match,
        Phase::Share,
        Phase::Cascade,
        Phase::Vars,
        Phase::Values,
        Phase::PaintStyle,
        Phase::TakeStyle,
        Phase::Deliver,
        Phase::Block,
        Phase::Flex,
        Phase::Grid,
        Phase::Leaf,
        Phase::Measure,
        Phase::Apply,
    ] {
        assert!(r.phase(p).is_some(), "{} not entered", p.name());
    }
    assert_eq!(r.counter(Counter::Solves), 1);
    assert_eq!(r.counter(Counter::LayoutPasses), 1);
    // The tree's nodes and the document root (`nuc_document_root`, since base): styled first, once per stylesheet, in
    // no tree (a second tree on the same sheet restyles its own nodes only). Each node once.
    assert_eq!(r.counter(Counter::Restyled), nodes as u64 + 1);
    assert_eq!(r.distribution(PerNode::Restyle).max, 1);
    // Alike cards share their styles: only the first of each kind computes its own.
    assert!(r.counter(Counter::Shared) >= (CARDS as u64 - 1) * 4);
    assert_eq!(r.counter(Counter::Frames), nodes as u64);
    assert!(r.counter(Counter::MeasureCalls) >= CARDS as u64);
    assert_eq!(r.distribution(PerNode::Measure).nodes, CARDS as u64);
    assert_eq!(r.distribution(PerNode::Flex).nodes, 1 + CARDS as u64 * 2);
    assert_eq!(r.distribution(PerNode::Grid).nodes, 1);
    assert_eq!(r.distribution(PerNode::Restyle).nodes, nodes as u64 + 1);
    // The measure callback is timed as a text's.
    let measure = r.phase(Phase::Measure).unwrap();
    assert!(measure.by_kind.iter().all(|(k, _)| *k == Kind::Text));
    // Self times add up within the outermost phases (Solve and Apply are the roots here).
    let roots =
        r.phase(Phase::Solve).unwrap().inclusive_ns + r.phase(Phase::Apply).unwrap().inclusive_ns;
    let sum: u64 = r.phases.iter().map(|p| p.self_ns).sum();
    assert!(
        sum <= roots + roots / 100 + 10_000,
        "self {sum} > roots {roots}"
    );
}

#[test]
fn an_unchanged_solve_restyles_nothing_and_measures_nothing() {
    load(CSS);
    let (root, _, _) = tree();
    solve(root);
    trace::take();
    solve(root);
    let r = trace::take();
    assert_eq!(r.counter(Counter::Restyled), 0);
    assert_eq!(r.counter(Counter::MeasureCalls), 0);
    assert_eq!(r.counter(Counter::CacheMissLayout), 0);
    assert_eq!(r.counter(Counter::CacheMissSize), 0);
    assert_eq!(r.counter(Counter::Frames), 0);
    assert!(r.counter(Counter::CacheHitLayout) >= 1);
}

#[test]
fn a_class_change_restyles_its_node_and_relays_out_its_branch() {
    load(CSS);
    let (root, cards, _) = tree();
    solve(root);
    trace::take();
    let c = "card selected";
    unsafe { nuc_node_set_class_name(cards[3], c.as_ptr().cast(), c.len()) };
    solve(root);
    let r = trace::take();
    assert!(r.counter(Counter::Restyled) >= 1);
    assert!(
        r.counter(Counter::Restyled) < 10,
        "{}",
        r.counter(Counter::Restyled)
    );
    // Only the changed card's own layout is computed anew among the cards: the others hit.
    assert!(r.counter(Counter::CacheHitLayout) >= CARDS as u64 - 1);
    assert!(r.counter(Counter::PaintBuffers) <= 1);
}

