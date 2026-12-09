//! The call log of the engine's trace (`--features trace`, src/trace.rs): every layout call and
//! measurement of a first layout, in order. It pins how many times each node of a card is laid out
//! and measured (docs/internals/TAFFY-PERF.md): a change that lowers a number changes it here, with the
//! reason. `cargo test -p nucss-engine --features trace --test calls`.
#![cfg(feature = "trace")]

use std::collections::HashMap;
use std::ffi::{c_int, c_void};
use std::sync::Mutex;

use nucss_engine::Node;
use nucss_engine::css_ffi::*;
use nucss_engine::ffi::*;
use nucss_engine::trace::{self, Answer, Event, Phase};

/// Serialize tests sharing the process-global trace log, stylesheet, and non-CSS node counter.
static LOCK: Mutex<()> = Mutex::new(());

fn destroy_tree(n: *mut Node) {
    unsafe {
        loop {
            let child = NLFirstChild(n);
            if child.is_null() {
                break;
            }
            NLRemoveChild(n, child);
            destroy_tree(child);
        }
        NLDestroy(n);
    }
}

const VIEW: u16 = 1;
const TEXT: u16 = 2;

/// conformance/bench/cards.ts's sheet (bench.ts), the part one card uses.
const CSS: &str = "
.list { display: flex; flex-direction: column; gap: 8px; padding: 12px; }
.card { display: flex; flex-direction: row; align-items: center; padding: 12px; gap: 10px; }
.avatar { width: 40px; height: 40px; flex-shrink: 0; }
.col { display: flex; flex-direction: column; flex: 1; min-width: 0; gap: 2px; }
.title { font-size: 16px; }
";

/// Words of 30 x 20 pt, wrapped to the width (the harnesses' label).
unsafe extern "C" fn label(ctx: *mut c_void, w: f32, wm: c_int, h: f32, hm: c_int) -> NLSize {
    let words = ctx as usize as f32;
    let natural = words * 30.0;
    let width = match wm {
        1 => w,
        2 => natural.min(w),
        _ => natural,
    };
    let lines = (words / (width / 30.0).floor().max(1.0)).ceil().max(1.0);
    let height = match hm {
        1 => h,
        2 => (lines * 20.0).min(h),
        _ => lines * 20.0,
    };
    NLSize { width, height }
}

unsafe extern "C" fn sink(_: *mut c_void, _: f32, _: f32, _: f32, _: f32) {}

fn css_node(element: u16, class: &str) -> *mut Node {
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

struct Card {
    root: *mut Node,
    card: *mut Node,
    avatar: *mut Node,
    col: *mut Node,
    texts: [*mut Node; 2],
}

/// A list with three cards (avatar, a column with a title of 3 words and a subtitle of 8).
/// A text's widest word (our `Text` tells it, `nuc_node_set_min_content`).
unsafe extern "C" fn widest_word(_: *mut c_void) -> f32 {
    30.0
}

/// With `text`, the texts tell their min-content width as our `Text` does; without, they are
/// NitroUI's own labels.
fn cards_with(text: bool) -> Card {
    let root = css_node(VIEW, "list");
    let mut first = None;
    for _ in 0..3 {
        let card = css_node(VIEW, "card");
        let avatar = css_node(VIEW, "avatar");
        let col = css_node(VIEW, "col");
        let title = css_node(TEXT, "title");
        let subtitle = css_node(TEXT, "title");
        unsafe {
            NLSetMeasureCallback(title, 3 as *mut c_void, Some(label));
            NLSetMeasureCallback(subtitle, 8 as *mut c_void, Some(label));
            if text {
                nuc_node_set_min_content(title, std::ptr::null_mut(), Some(widest_word));
                nuc_node_set_min_content(subtitle, std::ptr::null_mut(), Some(widest_word));
            }
            NLAppendChild(col, title);
            NLAppendChild(col, subtitle);
            NLAppendChild(card, avatar);
            NLAppendChild(card, col);
            NLAppendChild(root, card);
        }
        first.get_or_insert(Card {
            root,
            card,
            avatar,
            col,
            texts: [title, subtitle],
        });
    }
    first.unwrap()
}

/// Per node: algorithm runs (cache and Yoga's bounded reuse excluded) and measure callbacks.
fn tally(events: &[Event]) -> (HashMap<usize, u32>, HashMap<usize, u32>) {
    let mut runs = HashMap::new();
    let mut measures = HashMap::new();
    let mut depth = 0i32;
    for e in events {
        match *e {
            Event::Enter { .. } => depth += 1,
            Event::Leave { node, answer, .. } => {
                depth -= 1;
                assert!(depth >= 0, "a leave without its enter");
                if let Answer::Ran(_) = answer {
                    *runs.entry(node).or_insert(0) += 1;
                }
            }
            Event::Measure {
                node,
                reused: false,
                ..
            } => *measures.entry(node).or_insert(0) += 1,
            _ => {}
        }
    }
    assert_eq!(depth, 0, "every enter has its leave");
    (runs, measures)
}

#[test]
fn the_log_is_off_unless_started() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    load(CSS);
    let c = cards_with(false);
    unsafe { NLSolve(c.root, 500.0, 900.0) };
    assert!(trace::log_take().is_empty());
    destroy_tree(c.root);
}

#[test]
fn a_first_layout_of_a_card_with_classes() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    for text in [false, true] {
        load(CSS);
        let c = cards_with(text);
        trace::log_start();
        unsafe { NLSolve(c.root, 500.0, 900.0) };
        let events = trace::log_take();
        let (runs, measures) = tally(&events);
        // The card: laid out speculatively in the column's Step E (`known.height = None`) and
        // reused via a semantic cache hit when the column's final pass supplies its own height.
        assert_eq!(runs[&(c.card as usize)], 1);
        // The avatar (`width: 40px; height: 40px; flex-shrink: 0`): automatic minimum main size is
        // deferred (bounded by flex basis) and never forced, so it runs only its final layout.
        assert_eq!(runs[&(c.avatar as usize)], 1);
        // The column: laid out speculatively during the card's hypothetical cross-size pass and
        // reused via a semantic cache hit in the card's final pass (single flex pass total).
        assert_eq!(runs[&(c.col as usize)], 1);
        for t in c.texts {
            // Measured once at its width for its height; its layout run has known dimensions and no
            // scroll container above it (`!needs_overflow`), so Taffy's leaf returns early without
            // asking for content size a second time for either `Text` or NitroUI's own `Label`.
            assert_eq!(
                measures[&(t as usize)],
                1,
                "measure callbacks of a text ({text})"
            );
            assert_eq!(runs[&(t as usize)], 2, "leaf runs of a text");
        }
        let laid: Vec<_> = events
            .iter()
            .filter_map(|e| match *e {
                Event::Leave {
                    node,
                    answer: Answer::Ran(p),
                    ..
                } if node == c.col as usize => Some(p),
                _ => None,
            })
            .collect();
        assert_eq!(laid, [Phase::Flex; 1]);
        destroy_tree(c.root);
    }
}

fn prop_node() -> *mut Node {
    let n = NLCreate(1.0);
    unsafe { NLSetFrameCallback(n, std::ptr::null_mut(), Some(sink)) };
    n
}

/// conformance/bench/cards.ts's `cardsProps`: the same card through NitroUI's `layout` prop.
fn prop_cards() -> Card {
    const POINT: c_int = 0;
    const COLUMN: c_int = 0;
    const ROW: c_int = 1;
    const CENTER: c_int = 4;
    let root = prop_node();
    unsafe {
        NLSetFlexDirection(root, COLUMN);
        for e in 0..4 {
            NLSetPadding(root, e, 12.0, POINT);
        }
        NLSetRowGap(root, 8.0, POINT);
    }
    let mut first = None;
    for _ in 0..3 {
        let card = prop_node();
        let avatar = prop_node();
        let col = prop_node();
        let title = prop_node();
        let subtitle = prop_node();
        unsafe {
            NLSetFlexDirection(card, ROW);
            NLSetAlignItems(card, CENTER);
            for e in 0..4 {
                NLSetPadding(card, e, 12.0, POINT);
            }
            NLSetColumnGap(card, 10.0, POINT);
            NLSetWidth(avatar, 40.0, POINT);
            NLSetHeight(avatar, 40.0, POINT);
            NLSetFlexShrink(avatar, 0.0);
            NLSetFlexDirection(col, COLUMN);
            NLSetFlexGrow(col, 1.0);
            NLSetFlexShrink(col, 1.0);
            NLSetRowGap(col, 2.0, POINT);
            NLSetMeasureCallback(title, 3 as *mut c_void, Some(label));
            NLSetMeasureCallback(subtitle, 8 as *mut c_void, Some(label));
            NLAppendChild(col, title);
            NLAppendChild(col, subtitle);
            NLAppendChild(card, avatar);
            NLAppendChild(card, col);
            NLAppendChild(root, card);
        }
        first.get_or_insert(Card {
            root,
            card,
            avatar,
            col,
            texts: [title, subtitle],
        });
    }
    first.unwrap()
}

#[test]
fn a_first_layout_of_a_card_with_the_layout_prop() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    load(CSS);
    let c = prop_cards();
    trace::log_start();
    unsafe { NLSolve(c.root, 430.0, 932.0) };
    let events = trace::log_take();
    let (runs, measures) = tally(&events);
    // The column (`flexGrow: 1`, its basis its content): its max-content width, its height at the
    // flexed width, its layout. Inside the card's layout run both sizes are asked again under the
    // card's inner height: Yoga's rule (`bounded`) answers them, also the height, whose parent size
    // now has a height the column's style doesn't read.
    assert_eq!(runs[&(c.col as usize)], 3);
    for t in c.texts {
        // Its size at the bound width (at-most, reused by the column's cross pass) and its height
        // at the column's final width; its layout run has known dimensions and `!needs_overflow`,
        // skipping a third measure.
        assert_eq!(measures[&(t as usize)], 2, "measure callbacks of a text");
    }
    let card = c.card as usize;
    assert!(runs[&card] >= 2);
    destroy_tree(c.root);
}
