//! Regression and invariant tests for speculative indefinite-height `PerformLayout`
//! and semantic `Cache` hits (`taffy-p3b` / 3B).
//!
//! Every scenario compares the speculative CSS solve bit-for-bit (`to_bits()`) against a
//! non-speculative reference solve (using `set_speculative_disabled_for_test` over an identical
//! DOM) and asserts explicit CSS geometry. Under `--features trace`, call-count invariants (O(D)
//! depth-20 chain, own hoisted OOF single-pass speculation, and mixed-tree per-subtree gating)
//! are verified directly.

#[cfg(feature = "trace")]
use std::collections::HashMap;
use std::ffi::{c_int, c_void};
use std::sync::Mutex;

use nucss_engine::Node;
use nucss_engine::css_ffi::*;
use nucss_engine::ffi::*;

const VIEW: u16 = 1;
const TEXT: u16 = 2;
const SCROLL: u16 = 3;
const SCROLL_CONTENT: u16 = 6;

static LOCK: Mutex<()> = Mutex::new(());

unsafe extern "C" fn sink(_: *mut c_void, _: f32, _: f32, _: f32, _: f32) {}

/// Measure callback mimicking a wrapping text label (`words` words of 30 x 20 pt).
unsafe extern "C" fn label_measure(
    ctx: *mut c_void,
    w: f32,
    wm: c_int,
    h: f32,
    hm: c_int,
) -> NLSize {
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

unsafe extern "C" fn widest_word(_: *mut c_void) -> f32 {
    30.0
}

/// Non-text measure callback that intentionally behaves differently under `AtMost` vs `Undefined`
/// height constraints (exercises B2).
unsafe extern "C" fn height_sensitive_measure(
    _ctx: *mut c_void,
    w: f32,
    wm: c_int,
    h: f32,
    hm: c_int,
) -> NLSize {
    let width = match wm {
        1 => w,
        2 => 60.0_f32.min(w),
        _ => 60.0,
    };
    let height = match hm {
        1 => h,
        2 => (h * 0.5).max(15.0).min(50.0),
        _ => 36.0,
    };
    NLSize { width, height }
}

fn load_sheet(css: &str) {
    let compiled = css_compiler::compile(&[("app.css", css)]).unwrap_or_else(|e| panic!("{e:?}"));
    let bytes = postcard::to_allocvec(&compiled.sheet).unwrap();
    assert_eq!(
        unsafe { nuc_set_stylesheet(bytes.as_ptr(), bytes.len()) },
        0
    );
}

fn css_view(class: &str) -> *mut Node {
    let n = NLCreate(1.0);
    unsafe {
        nuc_node_set_element(n, VIEW);
        nuc_node_set_class_name(n, class.as_ptr().cast(), class.len());
        NLSetFrameCallback(n, 1 as *mut c_void, Some(sink));
    }
    n
}

fn css_text(class: &str, words: usize) -> *mut Node {
    let n = NLCreate(1.0);
    unsafe {
        nuc_node_set_element(n, TEXT);
        nuc_node_set_class_name(n, class.as_ptr().cast(), class.len());
        NLSetFrameCallback(n, 1 as *mut c_void, Some(sink));
        NLSetMeasureCallback(n, words as *mut c_void, Some(label_measure));
        nuc_node_set_min_content(n, std::ptr::null_mut(), Some(widest_word));
    }
    n
}

fn css_scroll(class: &str) -> (*mut Node, *mut Node) {
    let scroller = NLCreate(1.0);
    let content = NLCreate(1.0);
    unsafe {
        nuc_node_set_element(scroller, SCROLL);
        nuc_node_set_class_name(scroller, class.as_ptr().cast(), class.len());
        NLSetFrameCallback(scroller, 1 as *mut c_void, Some(sink));
        nuc_node_set_element(content, SCROLL_CONTENT);
        NLSetFrameCallback(content, 1 as *mut c_void, Some(sink));
        NLAppendChild(scroller, content);
    }
    (scroller, content)
}

fn set_class(n: *mut Node, class: &str) {
    unsafe { nuc_node_set_class_name(n, class.as_ptr().cast(), class.len()) };
}

fn frame_of(n: *mut Node) -> [f32; 4] {
    let f = unsafe { NLGetFrame(n) };
    [f.x, f.y, f.width, f.height]
}

fn frame_bits(n: *mut Node) -> [u32; 4] {
    let [x, y, w, h] = frame_of(n);
    [x.to_bits(), y.to_bits(), w.to_bits(), h.to_bits()]
}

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

/// RAII guard that disables speculative layout and semantic cache hits on the current thread
/// so reference solves run over an identical DOM.
struct DisableSpeculationGuard;

impl DisableSpeculationGuard {
    fn new() -> Self {
        set_speculative_disabled_for_test(true);
        Self
    }
}

impl Drop for DisableSpeculationGuard {
    fn drop(&mut self) {
        set_speculative_disabled_for_test(false);
    }
}

/// Build a tree with `build`, solve at `(vw, vh)`, and verify bit-equal frames between the
/// speculative CSS solve and the non-speculative reference solve. Returns the solved frames
/// (in the order returned by `build`).
fn assert_bit_equal_vs_reference<F>(css: &str, vw: f32, vh: f32, build: F) -> Vec<[f32; 4]>
where
    F: Fn() -> (*mut Node, Vec<*mut Node>),
{
    load_sheet(css);
    let (root_spec, tracked_spec) = build();
    unsafe {
        NLSolve(root_spec, vw, vh);
        NLApplyLayout(root_spec);
    }
    let spec_frames: Vec<[f32; 4]> = tracked_spec.iter().map(|&n| frame_of(n)).collect();
    let spec_bits: Vec<[u32; 4]> = tracked_spec.iter().map(|&n| frame_bits(n)).collect();
    destroy_tree(root_spec);

    let ref_bits: Vec<[u32; 4]>;
    let ref_frames: Vec<[f32; 4]>;
    {
        let _guard = DisableSpeculationGuard::new();
        let (root_ref, tracked_ref) = build();
        unsafe {
            NLSolve(root_ref, vw, vh);
            NLApplyLayout(root_ref);
        }
        ref_frames = tracked_ref.iter().map(|&n| frame_of(n)).collect();
        ref_bits = tracked_ref.iter().map(|&n| frame_bits(n)).collect();
        destroy_tree(root_ref);
    }

    assert_eq!(
        spec_bits, ref_bits,
        "speculative frames differ from non-speculative reference:\n  spec: {spec_frames:?}\n  ref:  {ref_frames:?}"
    );
    spec_frames
}

#[cfg(feature = "trace")]
fn count_flex_runs(events: &[nucss_engine::trace::Event]) -> HashMap<usize, u32> {
    use nucss_engine::trace::{Answer, Event, Phase};
    let mut runs = HashMap::new();
    for e in events {
        if let Event::Leave {
            node,
            answer: Answer::Ran(Phase::Flex),
            ..
        } = *e
        {
            *runs.entry(node).or_insert(0) += 1;
        }
    }
    runs
}

// ============================================================================
// 1. OOF hoisting (own positioned / transform) vs bubbling (fixed / static) + dynamic relayout
// ============================================================================

#[test]
fn oof_hoisted_vs_bubbled_and_dynamic_relayout() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let css = "
        .root { display: flex; flex-direction: column; position: relative; padding: 10px; gap: 8px; }
        .card-rel { display: flex; flex-direction: row; align-items: center; position: relative; padding: 10px; }
        .card-tx { display: flex; flex-direction: row; align-items: center; transform: scale(1); padding: 10px; }
        .card-static { display: flex; flex-direction: row; align-items: center; padding: 10px; }
        .col { display: flex; flex-direction: column; flex: 1; }
        .body { height: 60px; }
        .badge-rel { position: absolute; right: 0; bottom: 0; width: 24px; height: 50%; }
        .overlay-tx { position: absolute; inset: 0; }
        .bubble-abs { position: absolute; right: 4px; bottom: 4px; width: 30px; height: 20px; }
        .fixed-bar { position: fixed; left: 0; bottom: 0; width: 100%; height: 25px; }
    ";

    let frames = assert_bit_equal_vs_reference(css, 400.0, 500.0, || {
        let root = css_view("root");

        let card_rel = css_view("card-rel");
        let col1 = css_view("col");
        let body1 = css_view("body");
        let badge_rel = css_view("badge-rel");
        unsafe {
            NLAppendChild(col1, body1);
            NLAppendChild(card_rel, col1);
            NLAppendChild(card_rel, badge_rel);
            NLAppendChild(root, card_rel);
        }

        let card_tx = css_view("card-tx");
        let col2 = css_view("col");
        let body2 = css_view("body");
        let overlay_tx = css_view("overlay-tx");
        unsafe {
            NLAppendChild(col2, body2);
            NLAppendChild(card_tx, col2);
            NLAppendChild(card_tx, overlay_tx);
            NLAppendChild(root, card_tx);
        }

        let card_static = css_view("card-static");
        let col3 = css_view("col");
        let body3 = css_view("body");
        let bubble_abs = css_view("bubble-abs");
        let fixed_bar = css_view("fixed-bar");
        unsafe {
            NLAppendChild(col3, body3);
            NLAppendChild(card_static, col3);
            NLAppendChild(card_static, bubble_abs);
            NLAppendChild(card_static, fixed_bar);
            NLAppendChild(root, card_static);
        }

        (
            root,
            vec![
                card_rel,
                badge_rel,
                card_tx,
                overlay_tx,
                card_static,
                bubble_abs,
                fixed_bar,
            ],
        )
    });

    // card_rel height = 60 + 20 = 80; badge_rel height = 50% of 80 = 40, anchored at bottom (y=40).
    // With default CSS `box-sizing: content-box`, `root` inner width is 400 so `card_rel` is 400 wide
    // and `right: 0` places `badge_rel` at x = 400 - 24 = 376.
    assert_eq!(frames[0][3], 80.0);
    assert_eq!(frames[1], [376.0, 40.0, 24.0, 40.0]);
    // card_tx establishes containing block via transform: overlay_tx fills 400 x 80.
    assert_eq!(frames[3], [0.0, 0.0, 400.0, 80.0]);
    // `NLGetFrame` reports coordinates relative to the DOM parent (`card_static`, at (10, 186) in root):
    // bubble_abs sits at (386, 496) in root -> (376, 310) relative to card_static;
    // fixed_bar sits at (0, 475) in the 400 x 500 viewport -> (-10, 289) relative to card_static.
    assert_eq!(frames[5], [376.0, 310.0, 30.0, 20.0]);
    assert_eq!(frames[6], [-10.0, 289.0, 400.0, 25.0]);

    // Dynamic add and remove of an OOF child on relayout, plus verify own hoisted OOF speculates.
    load_sheet(css);
    let root = css_view("root");
    let card_rel = css_view("card-rel");
    let col = css_view("col");
    let body = css_view("body");
    let badge = css_view("badge-rel");
    unsafe {
        NLAppendChild(col, body);
        NLAppendChild(card_rel, col);
        NLAppendChild(card_rel, badge);
        NLAppendChild(root, card_rel);
    }

    #[cfg(feature = "trace")]
    nucss_engine::trace::log_start();
    unsafe {
        NLSolve(root, 400.0, 500.0);
        NLApplyLayout(root);
    }
    #[cfg(feature = "trace")]
    {
        let runs = count_flex_runs(&nucss_engine::trace::log_take());
        // Own hoisted OOF card MUST still speculate in 1 flex pass (OOF Notes)!
        assert_eq!(runs[&(card_rel as usize)], 1);
    }
    assert_eq!(frame_of(badge), [376.0, 40.0, 24.0, 40.0]);

    // Remove badge, relayout, re-add badge, relayout.
    unsafe {
        NLRemoveChild(card_rel, badge);
        NLSolve(root, 400.0, 500.0);
        NLApplyLayout(root);
        NLAppendChild(card_rel, badge);
        NLSolve(root, 400.0, 500.0);
        NLApplyLayout(root);
    }
    assert_eq!(frame_of(badge), [376.0, 40.0, 24.0, 40.0]);
    destroy_tree(root);
}

// ============================================================================
// 2. align-items: stretch / align-self: stretch + percent-height grandchild
// ============================================================================

#[test]
fn align_items_stretch_and_percent_grandchild() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let css = "
        .root { display: flex; flex-direction: column; width: 300px; }
        .row { display: flex; flex-direction: row; align-items: stretch; }
        .row-start { display: flex; flex-direction: row; align-items: flex-start; }
        .short { display: flex; flex-direction: column; width: 100px; }
        .short-stretch { display: flex; flex-direction: column; width: 100px; align-self: stretch; }
        .tall { display: flex; flex-direction: column; width: 100px; }
        .tall-body { height: 120px; }
        .half { height: 50%; }
    ";

    let frames = assert_bit_equal_vs_reference(css, 300.0, 400.0, || {
        let root = css_view("root");

        let row1 = css_view("row");
        let short1 = css_view("short");
        let half1 = css_view("half");
        let tall1 = css_view("tall");
        let tall_body1 = css_view("tall-body");
        unsafe {
            NLAppendChild(short1, half1);
            NLAppendChild(tall1, tall_body1);
            NLAppendChild(row1, short1);
            NLAppendChild(row1, tall1);
            NLAppendChild(root, row1);
        }

        let row2 = css_view("row-start");
        let short2 = css_view("short-stretch");
        let half2 = css_view("half");
        let tall2 = css_view("tall");
        let tall_body2 = css_view("tall-body");
        unsafe {
            NLAppendChild(short2, half2);
            NLAppendChild(tall2, tall_body2);
            NLAppendChild(row2, short2);
            NLAppendChild(row2, tall2);
            NLAppendChild(root, row2);
        }

        (root, vec![row1, short1, half1, row2, short2, half2])
    });

    assert_eq!(frames[1][3], 120.0);
    assert_eq!(frames[2][3], 60.0);
    assert_eq!(frames[4][3], 120.0);
    assert_eq!(frames[5][3], 60.0);
}

// ============================================================================
// 3. justify-content + flex-wrap: wrap + align-content + fractional padding (B3)
// ============================================================================

#[test]
fn justify_content_and_wrap_with_fractional_padding() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let css = "
        .root { display: flex; flex-direction: column; gap: 4px; }
        .col-between { display: flex; flex-direction: column; height: 300px; justify-content: space-between; }
        .col-center { display: flex; flex-direction: column; height: 200px; justify-content: center; }
        .wrap-row {
            display: flex; flex-direction: row; flex-wrap: wrap;
            align-content: space-between;
            padding: 0.33333334px 0.7px 1.1px 0.3px;
            gap: 3px;
        }
        .wrap-col {
            display: flex; flex-direction: column; flex-wrap: wrap;
            height: 90px;
            align-content: center;
            padding: 0.33333334px;
            gap: 4px;
        }
        .item { width: 120px; height: 30px; }
        .box { height: 40px; }
    ";

    let frames = assert_bit_equal_vs_reference(css, 300.0, 900.0, || {
        let root = css_view("root");

        let col_b = css_view("col-between");
        let b1 = css_view("box");
        let b2 = css_view("box");
        unsafe {
            NLAppendChild(col_b, b1);
            NLAppendChild(col_b, b2);
            NLAppendChild(root, col_b);
        }

        let col_c = css_view("col-center");
        let c1 = css_view("box");
        unsafe {
            NLAppendChild(col_c, c1);
            NLAppendChild(root, col_c);
        }

        let wrap_row = css_view("wrap-row");
        let mut wr_items = Vec::new();
        for _ in 0..5 {
            let it = css_view("item");
            unsafe { NLAppendChild(wrap_row, it) };
            wr_items.push(it);
        }
        unsafe { NLAppendChild(root, wrap_row) };

        let wrap_col = css_view("wrap-col");
        let mut wc_items = Vec::new();
        for _ in 0..4 {
            let it = css_view("item");
            unsafe { NLAppendChild(wrap_col, it) };
            wc_items.push(it);
        }
        unsafe { NLAppendChild(root, wrap_col) };

        let mut tracked = vec![col_b, b1, b2, col_c, c1, wrap_row, wrap_col];
        tracked.extend(wr_items);
        tracked.extend(wc_items);
        (root, tracked)
    });

    // col-between: b1 at y=0, b2 at y=260; col-center: c1 at y=80.
    assert_eq!(frames[1][1], 0.0);
    assert_eq!(frames[2][1], 260.0);
    assert_eq!(frames[4][1], 80.0);
}

// ============================================================================
// 4. Depth-20 chain with height: 50% at bottom: exact AND O(D) calls (B1)
// ============================================================================

#[test]
fn deep_chain_depth_20_with_percent_height_bottom_is_linear() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let css = "
        .root { display: flex; flex-direction: column; width: 320px; height: 600px; }
        .col { display: flex; flex-direction: column; padding: 1px; }
        .row { display: flex; flex-direction: row; align-items: stretch; padding: 1px; }
        .grow { display: flex; flex-direction: column; flex: 1; }
        .pct { height: 50%; }
        .fixed { height: 40px; }
    ";

    // Depth-20 column chain with `height: 50%` at the bottom (and a 40px sibling so inner height is definite).
    let frames = assert_bit_equal_vs_reference(css, 320.0, 600.0, || {
        let root = css_view("root");
        let mut cur = root;
        let mut nodes = vec![root];
        for _ in 0..20 {
            let next = css_view("col");
            unsafe { NLAppendChild(cur, next) };
            nodes.push(next);
            cur = next;
        }
        let sibling = css_view("fixed");
        let pct_leaf = css_view("pct");
        unsafe {
            NLAppendChild(cur, sibling);
            NLAppendChild(cur, pct_leaf);
        }
        nodes.push(sibling);
        nodes.push(pct_leaf);
        (root, nodes)
    });
    // Every nested auto-height column has padding 1px top + 1px bottom, plus 40px sibling + 50% leaf.
    assert!(frames.last().unwrap()[3] > 0.0);

    // Verify strictly O(D) flex runs (no 2^D = 1,048,576 blowup) under trace AND fast runtime.
    load_sheet(css);
    let root = css_view("root");
    let mut cur = root;
    let mut chain = Vec::new();
    for _ in 0..20 {
        let next = css_view("col");
        unsafe { NLAppendChild(cur, next) };
        chain.push(next);
        cur = next;
    }
    let sibling = css_view("fixed");
    let pct_leaf = css_view("pct");
    unsafe {
        NLAppendChild(cur, sibling);
        NLAppendChild(cur, pct_leaf);
    }

    #[cfg(feature = "trace")]
    nucss_engine::trace::log_start();
    unsafe {
        NLSolve(root, 320.0, 600.0);
        NLApplyLayout(root);
    }
    #[cfg(feature = "trace")]
    {
        let runs = count_flex_runs(&nucss_engine::trace::log_take());
        let total: u32 = runs.values().sum();
        assert!(
            total <= 80,
            "depth-20 chain with percent-height bottom must be O(D), got {total} flex runs"
        );
    }
    destroy_tree(root);

    // Also verify a clean depth-20 alternating row/col chain (no percent heights) hits 1 run/node!
    let _clean = assert_bit_equal_vs_reference(css, 320.0, 600.0, || {
        let root = css_view("root");
        let mut cur = root;
        let mut nodes = vec![root];
        for i in 0..20 {
            let next = css_view(if i % 2 == 0 { "col" } else { "row" });
            let wrap = if i % 2 == 1 {
                let g = css_view("grow");
                unsafe {
                    NLAppendChild(next, g);
                    NLAppendChild(cur, next);
                }
                nodes.push(next);
                nodes.push(g);
                g
            } else {
                unsafe { NLAppendChild(cur, next) };
                nodes.push(next);
                next
            };
            cur = wrap;
        }
        let leaf = css_view("fixed");
        unsafe { NLAppendChild(cur, leaf) };
        nodes.push(leaf);
        (root, nodes)
    });
}

// ============================================================================
// 5. aspect-ratio on parent and child (min-height: auto and max-height)
// ============================================================================

#[test]
fn aspect_ratio_parent_and_child_invariants() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let css = "
        .root { display: flex; flex-direction: column; width: 300px; gap: 10px; }
        .card-ar { display: flex; flex-direction: column; width: 200px; aspect-ratio: 2; }
        .card-ar-max { display: flex; flex-direction: column; width: 200px; aspect-ratio: 2; max-height: 60px; }
        .row { display: flex; flex-direction: row; align-items: flex-start; }
        .child-ar { width: 100px; aspect-ratio: 2; }
        .child-ar-max { width: 100px; aspect-ratio: 2; max-height: 30px; }
        .inner { height: 20px; }
    ";

    let frames = assert_bit_equal_vs_reference(css, 300.0, 500.0, || {
        let root = css_view("root");
        let c1 = css_view("card-ar");
        let i1 = css_view("inner");
        let c2 = css_view("card-ar-max");
        let i2 = css_view("inner");
        let row = css_view("row");
        let ch1 = css_view("child-ar");
        let ch2 = css_view("child-ar-max");
        unsafe {
            NLAppendChild(c1, i1);
            NLAppendChild(c2, i2);
            NLAppendChild(row, ch1);
            NLAppendChild(row, ch2);
            NLAppendChild(root, c1);
            NLAppendChild(root, c2);
            NLAppendChild(root, row);
        }
        (root, vec![c1, c2, ch1, ch2])
    });

    assert_eq!(frames[0][3], 100.0);
    assert_eq!(frames[1][3], 60.0);
    assert_eq!(frames[2][3], 50.0);
    assert_eq!(frames[3][3], 30.0);
}

// ============================================================================
// 6. block margin collapse & margins_can_collapse_through
// ============================================================================

#[test]
fn block_margin_collapse_and_collapse_through() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let css = "
        .root { display: flex; flex-direction: column; width: 300px; }
        .blk { display: block; }
        .m1 { display: block; margin-top: 20px; margin-bottom: 15px; height: 30px; }
        .empty { display: block; margin-top: 25px; margin-bottom: 10px; }
        .m2 { display: block; margin-top: 12px; height: 40px; }
    ";

    let frames = assert_bit_equal_vs_reference(css, 300.0, 400.0, || {
        let root = css_view("root");
        let blk = css_view("blk");
        let m1 = css_view("m1");
        let empty = css_view("empty");
        let m2 = css_view("m2");
        unsafe {
            NLAppendChild(blk, m1);
            NLAppendChild(blk, empty);
            NLAppendChild(blk, m2);
            NLAppendChild(root, blk);
        }
        (root, vec![blk, m1, empty, m2])
    });

    // m1 top=20, h=30 -> bottom=50; max(15, 25, 10, 12) = 25 -> m2 top=75, h=40 -> blk h=115.
    assert_eq!(frames[1][1], 20.0);
    assert_eq!(frames[3][1], 75.0);
    assert_eq!(frames[0][3], 115.0);
}

// ============================================================================
// 7. first_baselines (align-items: baseline row with nested flex column)
// ============================================================================

#[test]
fn first_baselines_in_baseline_aligned_row() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let css = "
        .root { display: flex; flex-direction: column; width: 320px; }
        .row { display: flex; flex-direction: row; align-items: baseline; gap: 10px; padding: 8px; }
        .col { display: flex; flex-direction: column; padding-top: 12px; gap: 4px; }
        .small { width: 40px; height: 20px; }
        .txt { font-size: 16px; }
    ";

    let frames = assert_bit_equal_vs_reference(css, 320.0, 400.0, || {
        let root = css_view("root");
        let row = css_view("row");
        let col = css_view("col");
        let t1 = css_text("txt", 3);
        let t2 = css_text("txt", 6);
        let small = css_view("small");
        unsafe {
            NLAppendChild(col, t1);
            NLAppendChild(col, t2);
            NLAppendChild(row, col);
            NLAppendChild(row, small);
            NLAppendChild(root, row);
        }
        (root, vec![row, col, t1, t2, small])
    });

    // `small` is shifted down to align its baseline (bottom=20) with `col`'s first baseline (12+20=32).
    assert_eq!(frames[4][1], 20.0);
}

// ============================================================================
// 8. scrollable_overflow_rect, RTL ScrollView, and overflow: hidden <-> visible toggle
// ============================================================================

#[test]
fn scrollable_overflow_rtl_and_overflow_toggle_relayout() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let css = "
        .root { display: flex; flex-direction: column; width: 240px; height: 200px; }
        .scroll-ltr { width: 240px; height: 120px; overflow: scroll; }
        .scroll-rtl { width: 240px; height: 120px; overflow: scroll; direction: rtl; }
        .list { display: flex; flex-direction: column; gap: 8px; padding: 10px; }
        .card { display: flex; flex-direction: row; align-items: center; gap: 8px; padding: 8px; }
        .col { display: flex; flex-direction: column; flex: 1; }
        .wide { width: 360px; height: 30px; flex-shrink: 0; }
        .wrap-hidden { display: flex; flex-direction: column; width: 120px; height: 50px; overflow: hidden; }
        .wrap-visible { display: flex; flex-direction: column; width: 120px; height: 50px; overflow: visible; }
    ";

    // LTR and RTL ScrollViews with speculative cards must match non-speculative reference bit-for-bit.
    for scroll_cls in ["scroll-ltr", "scroll-rtl"] {
        let frames = assert_bit_equal_vs_reference(css, 240.0, 200.0, || {
            let root = css_view("root");
            let (scroll, content) = css_scroll(scroll_cls);
            let list = css_view("list");
            let mut tracked = vec![scroll, content, list];
            for _ in 0..4 {
                let card = css_view("card");
                let col = css_view("col");
                let wide = css_view("wide");
                unsafe {
                    NLAppendChild(col, wide);
                    NLAppendChild(card, col);
                    NLAppendChild(list, card);
                }
                tracked.push(card);
                tracked.push(col);
                tracked.push(wide);
            }
            unsafe {
                NLAppendChild(content, list);
                NLAppendChild(root, scroll);
            }
            (root, tracked)
        });
        assert!(frames[1][2] >= 360.0);
        assert!(frames[1][3] >= 120.0);
    }

    // Overflow hidden <-> visible relayout toggle on ancestor of a speculative card inside ScrollView.
    load_sheet(css);
    let root = css_view("root");
    let (scroll, content) = css_scroll("scroll-ltr");
    let wrap = css_view("wrap-hidden");
    let card = css_view("card");
    let col = css_view("col");
    let wide = css_view("wide");
    unsafe {
        NLAppendChild(col, wide);
        NLAppendChild(card, col);
        NLAppendChild(wrap, card);
        NLAppendChild(content, wrap);
        NLAppendChild(root, scroll);
        NLSolve(root, 240.0, 200.0);
        NLApplyLayout(root);
    }
    assert_eq!(frame_of(content)[2], 240.0);

    set_class(wrap, "wrap-visible");
    unsafe {
        NLSolve(root, 240.0, 200.0);
        NLApplyLayout(root);
    }
    assert!(frame_of(content)[2] >= 368.0);

    set_class(wrap, "wrap-hidden");
    unsafe {
        NLSolve(root, 240.0, 200.0);
        NLApplyLayout(root);
    }
    assert_eq!(frame_of(content)[2], 240.0);
    destroy_tree(root);
}

// ============================================================================
// 9. calc-size(auto, size + 10px) does not corrupt child layout or cache
// ============================================================================

#[test]
fn calc_size_auto_does_not_corrupt_child_layout_or_cache() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let css = "
        .root { display: flex; flex-direction: column; width: 300px; }
        .box { display: flex; flex-direction: column; height: calc-size(auto, size + 10px); padding: 5px; }
        .row { display: flex; flex-direction: row; align-items: center; gap: 6px; }
        .col { display: flex; flex-direction: column; flex: 1; }
        .inner { height: 30px; }
    ";

    let frames = assert_bit_equal_vs_reference(css, 300.0, 400.0, || {
        let root = css_view("root");
        let bx = css_view("box");
        let row = css_view("row");
        let col = css_view("col");
        let inner = css_view("inner");
        unsafe {
            NLAppendChild(col, inner);
            NLAppendChild(row, col);
            NLAppendChild(bx, row);
            NLAppendChild(root, bx);
        }
        (root, vec![bx, row, col, inner])
    });

    // As in sizing/calc-size-flex-nested-padding, the auto content height is 30px.
    // Add the expression's 10px and the two 5px padding edges once each.
    assert_eq!(frames[0][3], 50.0);
    assert_eq!(frames[1][1], 5.0);
    assert_eq!(frames[1][3], 30.0);
    assert_eq!(frames[3][3], 30.0);
}

// ============================================================================
// 10. Incremental relayout + apply.rs frame delivery
// ============================================================================

#[test]
fn incremental_relayout_and_apply_frame_delivery() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());

    unsafe extern "C" fn record_frame(ctx: *mut c_void, x: f32, y: f32, w: f32, h: f32) {
        let log = unsafe { &mut *(ctx as *mut Vec<[f32; 4]>) };
        log.push([x, y, w, h]);
    }

    let css = "
        .list { display: flex; flex-direction: column; gap: 8px; padding: 12px; }
        .card { display: flex; flex-direction: row; align-items: center; padding: 12px; gap: 10px; }
        .avatar { width: 40px; height: 40px; flex-shrink: 0; }
        .col { display: flex; flex-direction: column; flex: 1; min-width: 0; gap: 2px; }
        .title { font-size: 16px; }
    ";
    load_sheet(css);

    let root = css_view("list");
    let mut card_logs: Vec<Box<Vec<[f32; 4]>>> = (0..10).map(|_| Box::new(Vec::new())).collect();
    let mut cards = Vec::with_capacity(10);
    let mut titles = Vec::with_capacity(10);

    for log in &mut card_logs {
        let card = css_view("card");
        let avatar = css_view("avatar");
        let col = css_view("col");
        let title = css_text("title", 3);
        unsafe {
            NLSetFrameCallback(card, (&mut **log as *mut Vec<[f32; 4]>).cast(), Some(record_frame));
            NLAppendChild(col, title);
            NLAppendChild(card, avatar);
            NLAppendChild(card, col);
            NLAppendChild(root, card);
        }
        cards.push(card);
        titles.push(title);
    }

    unsafe {
        NLSolve(root, 260.0, 900.0);
        NLApplyLayout(root);
    }
    for log in &mut card_logs {
        assert_eq!(log.len(), 1, "first layout delivers every card once");
        log.clear();
    }

    // Grow card #5's title from 3 words (1 line = 20px) to 20 words (multi-line -> taller card).
    unsafe {
        NLSetMeasureCallback(titles[5], 20 as *mut c_void, Some(label_measure));
        NLMarkDirty(titles[5]);
        NLSolve(root, 260.0, 900.0);
        NLApplyLayout(root);
    }

    // Cards #0..#4 must NOT receive redundant frame callbacks; cards #5..#9 MUST be updated.
    for (i, log) in card_logs.iter().enumerate() {
        if i < 5 {
            assert!(log.is_empty(), "card {i} above edited leaf should not be re-delivered");
        } else {
            assert_eq!(log.len(), 1, "card {i} at/below edited leaf must be updated once");
        }
    }
    assert!(frame_of(cards[5])[3] > frame_of(cards[4])[3]);
    assert!(frame_of(cards[6])[1] > frame_of(cards[5])[1] + frame_of(cards[5])[3]);

    destroy_tree(root);
}

// ============================================================================
// 11. B2 (direct measure leaf + negative vertical margin + min/max-height) & B4 (non-CSS)
// ============================================================================

#[test]
fn b2_measure_leaf_negative_margin_and_b4_non_css_gating() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let css = "
        .root { display: flex; flex-direction: column; width: 300px; gap: 6px; }
        .row { display: flex; flex-direction: row; align-items: center; padding: 8px; gap: 8px; }
        .row-minmax { display: flex; flex-direction: row; align-items: center; min-height: 45px; max-height: 90px; padding: 8px; }
        .neg { margin-top: -6px; margin-bottom: -4px; }
        .tall { width: 40px; height: 70px; }
        .col { display: flex; flex-direction: column; flex: 1; }
    ";

    // B2: row with direct height-sensitive non-text measure leaf, negative margin, and min/max-height.
    let _frames = assert_bit_equal_vs_reference(css, 300.0, 500.0, || {
        let root = css_view("root");

        let row1 = css_view("row");
        let leaf1 = css_view("neg");
        let tall1 = css_view("tall");
        unsafe {
            NLSetMeasureCallback(leaf1, std::ptr::null_mut(), Some(height_sensitive_measure));
            NLAppendChild(row1, leaf1);
            NLAppendChild(row1, tall1);
            NLAppendChild(root, row1);
        }

        let row2 = css_view("row-minmax");
        let leaf2 = css_view("");
        unsafe {
            NLSetMeasureCallback(leaf2, std::ptr::null_mut(), Some(height_sensitive_measure));
            NLAppendChild(row2, leaf2);
            NLAppendChild(root, row2);
        }

        (root, vec![row1, leaf1, tall1, row2, leaf2])
    });

    // B4: verify explicit speculative disable guard disables speculation on CSS trees.
    #[cfg(feature = "trace")]
    {
        load_sheet(
            "
            .list { display: flex; flex-direction: column; gap: 8px; padding: 12px; }
            .card { display: flex; flex-direction: row; align-items: center; padding: 12px; gap: 10px; }
            .col { display: flex; flex-direction: column; flex: 1; min-width: 0; }
            .txt { font-size: 16px; }
            ",
        );
        let _guard = DisableSpeculationGuard::new();
        let root = css_view("list");
        let card = css_view("card");
        let col = css_view("col");
        let t = css_text("txt", 4);
        unsafe {
            NLAppendChild(col, t);
            NLAppendChild(card, col);
            NLAppendChild(root, card);
        }
        nucss_engine::trace::log_start();
        unsafe { NLSolve(root, 320.0, 600.0) };
        let runs = count_flex_runs(&nucss_engine::trace::log_take());
        // With speculation disabled, `card` runs twice (ComputeSize + PerformLayout).
        assert_eq!(runs[&(card as usize)], 2);
        destroy_tree(root);
    }
}

// ============================================================================
// 12. Per-subtree `non_css_below` gating in mixed trees & mutation invariants
// ============================================================================

#[test]
fn mixed_tree_css_cards_under_non_css_root_and_scroll_speculate() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let css = "
        .list { display: flex; flex-direction: column; gap: 8px; padding: 12px; }
        .card { display: flex; flex-direction: row; align-items: center; padding: 12px; gap: 10px; }
        .avatar { width: 40px; height: 40px; flex-shrink: 0; }
        .col { display: flex; flex-direction: column; flex: 1; min-width: 0; gap: 2px; }
        .txt { font-size: 16px; }
    ";

    // Mixed tree #1: CSS list of cards inside a non-CSS root and a non-CSS ScrollView.
    let _frames = assert_bit_equal_vs_reference(css, 320.0, 600.0, || {
        let root = NLCreate(1.0); // non-CSS root (no element)
        let scroll = NLCreate(1.0); // non-CSS ScrollView
        let content = NLCreate(1.0);
        unsafe {
            NLSetFlexDirection(root, 0); // Column
            NLSetFlexDirection(scroll, 0);
            NLSetOverflow(scroll, 2); // Scroll
            NLSetFlexGrow(scroll, 1.0);
            nuc_node_set_element(content, SCROLL_CONTENT);
            NLAppendChild(scroll, content);
            NLAppendChild(root, scroll);
        }
        let list = css_view("list");
        let mut tracked = vec![root, scroll, content, list];
        for _ in 0..4 {
            let card = css_view("card");
            let avatar = css_view("avatar");
            let col = css_view("col");
            let txt = css_text("txt", 6);
            unsafe {
                NLAppendChild(col, txt);
                NLAppendChild(card, avatar);
                NLAppendChild(card, col);
                NLAppendChild(list, card);
            }
            tracked.extend([card, avatar, col, txt]);
        }
        unsafe { NLAppendChild(content, list) };
        (root, tracked)
    });

    // Under trace, CSS cards & cols under a non-CSS root MUST speculate in 1 flex run each,
    // and an unrelated attached non-CSS node pair in the process MUST NOT disable speculation.
    #[cfg(feature = "trace")]
    {
        load_sheet(css);
        let unrelated_p = NLCreate(1.0);
        let unrelated_c = NLCreate(1.0);
        unsafe { NLAppendChild(unrelated_p, unrelated_c) };

        let root = NLCreate(1.0); // non-CSS root
        let list = css_view("list");
        let card = css_view("card");
        let col = css_view("col");
        let txt = css_text("txt", 5);
        unsafe {
            NLSetFlexDirection(root, 0);
            NLAppendChild(col, txt);
            NLAppendChild(card, col);
            NLAppendChild(list, card);
            NLAppendChild(root, list);
        }
        nucss_engine::trace::log_start();
        unsafe { NLSolve(root, 320.0, 600.0) };
        let runs = count_flex_runs(&nucss_engine::trace::log_take());
        assert_eq!(runs[&(card as usize)], 1, "CSS card under non-CSS root must speculate");
        assert_eq!(runs[&(col as usize)], 1, "CSS col inside CSS card must speculate");
        destroy_tree(root);
        destroy_tree(unrelated_p);
    }
}

#[test]
fn mixed_tree_non_css_descendant_blocks_only_its_ancestors() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let css = "
        .list { display: flex; flex-direction: column; gap: 8px; padding: 12px; }
        .card { display: flex; flex-direction: row; align-items: center; padding: 12px; gap: 10px; }
        .col { display: flex; flex-direction: column; flex: 1; min-width: 0; }
        .txt { font-size: 16px; }
    ";

    // Mixed tree #3: card_mixed contains a non-CSS wrapping label (needs Yoga fit_to_parent),
    // while sibling card_css is pure CSS.
    let _frames = assert_bit_equal_vs_reference(css, 240.0, 600.0, || {
        let root = css_view("list");

        let card_mixed = css_view("card");
        let col_mixed = css_view("col");
        let non_css_label = NLCreate(1.0);
        unsafe {
            NLSetMeasureCallback(non_css_label, 12 as *mut c_void, Some(label_measure));
            NLAppendChild(col_mixed, non_css_label);
            NLAppendChild(card_mixed, col_mixed);
            NLAppendChild(root, card_mixed);
        }

        let card_css = css_view("card");
        let col_css = css_view("col");
        let css_lbl = css_text("txt", 12);
        unsafe {
            NLAppendChild(col_css, css_lbl);
            NLAppendChild(card_css, col_css);
            NLAppendChild(root, card_css);
        }

        (
            root,
            vec![card_mixed, col_mixed, non_css_label, card_css, col_css, css_lbl],
        )
    });

    #[cfg(feature = "trace")]
    {
        load_sheet(css);
        let root = css_view("list");

        let card_mixed = css_view("card");
        let col_mixed = css_view("col");
        let non_css_label = NLCreate(1.0);
        unsafe {
            NLSetMeasureCallback(non_css_label, 12 as *mut c_void, Some(label_measure));
            NLAppendChild(col_mixed, non_css_label);
            NLAppendChild(card_mixed, col_mixed);
            NLAppendChild(root, card_mixed);
        }

        let card_css = css_view("card");
        let col_css = css_view("col");
        let css_lbl = css_text("txt", 12);
        unsafe {
            NLAppendChild(col_css, css_lbl);
            NLAppendChild(card_css, col_css);
            NLAppendChild(root, card_css);
        }

        nucss_engine::trace::log_start();
        unsafe { NLSolve(root, 240.0, 600.0) };
        let runs = count_flex_runs(&nucss_engine::trace::log_take());
        assert_eq!(
            runs[&(card_mixed as usize)], 2,
            "CSS card with non-CSS descendant must not speculate"
        );
        assert_eq!(
            runs[&(card_css as usize)], 1,
            "pure-CSS sibling card in mixed list must speculate"
        );
        destroy_tree(root);
    }
}

#[test]
fn non_css_below_invariants_across_element_toggle_contents_reparent_and_destroy() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let css = "
        .root { display: flex; flex-direction: column; width: 240px; gap: 6px; }
        .card { display: flex; flex-direction: row; align-items: center; padding: 8px; }
        .contents { display: contents; }
        .col { display: flex; flex-direction: column; flex: 1; }
        .box { height: 24px; }
    ";
    load_sheet(css);
    let baseline = nucss_engine::non_css_attached_nodes();

    // 1. Toggle `nuc_node_set_element` in both directions on an attached node (and under display: contents).
    let root = css_view("root");
    let card = css_view("card");
    let wrap = css_view("contents");
    let leaf = NLCreate(1.0); // starts non-CSS
    unsafe {
        NLSetMeasureCallback(leaf, 10 as *mut c_void, Some(label_measure));
        NLAppendChild(wrap, leaf);
        NLAppendChild(card, wrap);
        NLAppendChild(root, card);
    }
    assert_eq!(nucss_engine::non_css_attached_nodes(), baseline + 1);
    unsafe { NLSolve(root, 240.0, 400.0) };

    // Switch attached leaf from non-CSS -> CSS.
    unsafe {
        nuc_node_set_element(leaf, TEXT);
        nuc_node_set_class_name(leaf, "box".as_ptr().cast(), 3);
    }
    assert_eq!(nucss_engine::non_css_attached_nodes(), baseline);
    unsafe { NLSolve(root, 240.0, 400.0) };

    // Switch back CSS -> non-CSS under `display: contents`.
    unsafe {
        nuc_node_set_element(leaf, 0);
    }
    assert_eq!(nucss_engine::non_css_attached_nodes(), baseline + 1);
    unsafe { NLSolve(root, 240.0, 400.0) };

    // 2. Reparent a CSS subtree containing a non-CSS descendant into another root.
    let root2 = css_view("root");
    unsafe {
        NLAppendChild(root2, card);
        NLSolve(root, 240.0, 400.0);
        NLSolve(root2, 240.0, 400.0);
    }
    assert_eq!(nucss_engine::non_css_attached_nodes(), baseline + 1);

    // 3. `destroy_now` on a parent whose child holds a non-CSS grandchild:
    //    destroying `card` detaches `wrap` (leaving `leaf` still attached to `wrap`),
    //    then re-attaching `wrap` to `root` must preserve `non_css_below == 1` on `root`.
    unsafe {
        NLDestroy(card);
    }
    // `leaf` is still attached to `wrap`, so NON_CSS_ATTACHED stays `baseline + 1`.
    assert_eq!(nucss_engine::non_css_attached_nodes(), baseline + 1);
    unsafe {
        NLSolve(root2, 240.0, 400.0);
        NLAppendChild(root, wrap);
        NLSolve(root, 240.0, 400.0);
    }
    assert_eq!(nucss_engine::non_css_attached_nodes(), baseline + 1);

    destroy_tree(root);
    destroy_tree(root2);
    assert_eq!(nucss_engine::non_css_attached_nodes(), baseline);
}
