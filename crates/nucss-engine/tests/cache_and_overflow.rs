//! Integration and regression tests for Phase 2 (`taffy-p2`):
//! class-list interning, bloom-free ancestor matching, compact `Node`/`CssNode` storage,
//! and conditional `scrollable_overflow_rect` / `PerformLayout` leaf measurement.

use std::ffi::c_void;

use nucss_engine::Node;
use nucss_engine::css_ffi::*;
use nucss_engine::ffi::*;

const VIEW: u16 = 1;

unsafe extern "C" fn on_frame(_: *mut c_void, _: f32, _: f32, _: f32, _: f32) {}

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
        NLSetFrameCallback(n, 1 as *mut c_void, Some(on_frame));
    }
    n
}

fn set_class(n: *mut Node, class: &str) {
    unsafe { nuc_node_set_class_name(n, class.as_ptr().cast(), class.len()) };
}

fn solve_and_apply(root: *mut Node, w: f32, h: f32) {
    unsafe {
        NLSolve(root, w, h);
        NLApplyLayout(root);
    }
}

fn frame_of(n: *mut Node) -> [f32; 4] {
    let f = unsafe { NLGetFrame(n) };
    [f.x, f.y, f.width, f.height]
}

fn destroy_all(nodes: &[*mut Node]) {
    for &n in nodes {
        unsafe { NLDestroy(n) };
    }
}

// ============================================================================
// Stage 2.1: ClassInterner
// ============================================================================

#[test]
fn class_interner_preserves_author_order_for_attribute_selectors() {
    load_sheet(
        r#"
        .root { display: flex; flex-direction: column; }
        .a.b { height: 20px; }
        [class^="a"] { width: 80px; }
        [class="b a"] { width: 120px; }
        "#,
    );
    let root = css_view("root");
    let first = css_view("a b");
    let second = css_view("b a");
    unsafe {
        NLAppendChild(root, first);
        NLAppendChild(root, second);
    }
    solve_and_apply(root, 300.0, 200.0);

    assert_eq!(frame_of(first), [0.0, 0.0, 80.0, 20.0]);
    assert_eq!(frame_of(second), [0.0, 20.0, 120.0, 20.0]);

    destroy_all(&[first, second, root]);
}

#[test]
fn class_interner_releases_all_dynamic_slots_on_destroy() {
    let before = nucss_engine::interned_class_lists();
    let mut nodes = Vec::with_capacity(2_000);
    for i in 0..2_000 {
        nodes.push(css_view(&format!("dynamic-class-{i} shared")));
    }
    assert!(nucss_engine::interned_class_lists() >= before + 2_000);
    destroy_all(&nodes);
    assert_eq!(nucss_engine::interned_class_lists(), before);
}

#[test]
fn class_interner_survives_stylesheet_reloads_and_document_root_changes() {
    load_sheet(
        "
        .root { display: flex; flex-direction: column; }
        .item { width: 50px; height: 10px; }
        :root.dark .item { width: 100px; }
        ",
    );
    let doc = nuc_document_root();
    let root = css_view("root");
    let item = css_view("item");
    unsafe { NLAppendChild(root, item) };
    solve_and_apply(root, 300.0, 200.0);
    assert_eq!(frame_of(item), [0.0, 0.0, 50.0, 10.0]);

    set_class(doc, "dark");
    solve_and_apply(root, 300.0, 200.0);
    assert_eq!(frame_of(item), [0.0, 0.0, 100.0, 10.0]);

    // Reload stylesheet with different sizes for the same interned classes.
    load_sheet(
        "
        .root { display: flex; flex-direction: column; }
        .item { width: 60px; height: 25px; }
        :root.dark .item { width: 140px; }
        ",
    );
    solve_and_apply(root, 300.0, 200.0);
    assert_eq!(frame_of(item), [0.0, 0.0, 140.0, 25.0]);

    set_class(doc, "");
    solve_and_apply(root, 300.0, 200.0);
    assert_eq!(frame_of(item), [0.0, 0.0, 60.0, 25.0]);

    destroy_all(&[item, root]);
}

// ============================================================================
// Stage 2.2: Bloom-free CssNode & shared empty Vars
// ============================================================================

#[test]
fn ancestor_bloom_handles_deep_descendants_siblings_attrs_and_scroll_content() {
    const SCROLL: u16 = 3;
    const SCROLL_CONTENT: u16 = 6;

    load_sheet(
        r#"
        .a { display: flex; flex-direction: column; }
        .b { display: flex; flex-direction: column; }
        .c { display: flex; flex-direction: column; width: 40px; }
        .d { width: 30px; height: 10px; flex-shrink: 0; }
        .a .b .c .d { width: 90px; }
        .a .b + .c { height: 35px; }
        [data-theme="dark"] .d { height: 45px; }
        .scroll .inside { width: 77px; height: 22px; }
        "#,
    );

    let a = css_view("a");
    let b = css_view("b");
    let c_in_b = css_view("c");
    let d = css_view("d");
    let c_sib = css_view("c");

    // ScrollView -> ScrollViewContent (anonymous) -> inside
    let scroll = NLCreate(1.0);
    let content = NLCreate(1.0);
    let inside = css_view("inside");
    unsafe {
        nuc_node_set_element(scroll, SCROLL);
        set_class(scroll, "scroll");
        NLSetFrameCallback(scroll, 1 as *mut c_void, Some(on_frame));
        nuc_node_set_element(content, SCROLL_CONTENT);
        NLSetFrameCallback(content, 1 as *mut c_void, Some(on_frame));

        NLAppendChild(c_in_b, d);
        NLAppendChild(b, c_in_b);
        NLAppendChild(a, b);
        NLAppendChild(a, c_sib);
        NLAppendChild(content, inside);
        NLAppendChild(scroll, content);
        NLAppendChild(a, scroll);
    }

    solve_and_apply(a, 300.0, 400.0);
    assert_eq!(frame_of(d)[2..4], [90.0, 10.0]);
    assert_eq!(frame_of(c_sib)[2..4], [40.0, 35.0]);
    assert_eq!(frame_of(inside)[2..4], [77.0, 22.0]);

    // Add data-theme="dark" on ancestor `a` -> updates attr_bloom and matches `[data-theme="dark"] .d`.
    let attr = b"data-theme";
    let val = b"dark";
    unsafe {
        nuc_node_set_attribute(
            a,
            attr.as_ptr().cast(),
            attr.len(),
            val.as_ptr().cast(),
            val.len(),
        );
    }
    solve_and_apply(a, 300.0, 400.0);
    assert_eq!(frame_of(d)[2..4], [90.0, 45.0]);

    // Remove data-theme -> clears attr_bloom and reverts `.d` height.
    unsafe {
        nuc_node_set_attribute(a, attr.as_ptr().cast(), attr.len(), std::ptr::null(), 0);
    }
    solve_and_apply(a, 300.0, 400.0);
    assert_eq!(frame_of(d)[2..4], [90.0, 10.0]);

    destroy_all(&[d, c_in_b, b, c_sib, inside, content, scroll, a]);
}

#[test]
fn custom_properties_readable_before_first_solve() {
    let n = css_view("card");
    let props = unsafe { nucss_engine::custom_properties_of(n) };
    assert!(props.is_empty());
    unsafe { NLDestroy(n) };
}

// ============================================================================
// Stage 2.3: RareCss zero-alloc, shared Rc<PaintList>, and Engine::paint_pending
// ============================================================================

#[test]
fn typical_css_nodes_allocate_no_rare_css() {
    load_sheet(
        "
        .list { display: flex; flex-direction: column; gap: 8px; padding: 12px; }
        .card { display: flex; flex-direction: row; padding: 8px; background-color: #fff; }
        .title { font-size: 16px; color: #111; }
        .badge { width: 24px; height: 24px; background-color: #09f; }
        .pill { width: 24px; height: 24px; background-color: #09f; border-radius: 12px; }
        ",
    );
    let list = css_view("list");
    let card = css_view("card");
    let title = css_view("title");
    let badge = css_view("badge");
    let pill = css_view("pill");
    unsafe {
        NLAppendChild(card, title);
        NLAppendChild(card, badge);
        NLAppendChild(card, pill);
        NLAppendChild(list, card);
    }
    solve_and_apply(list, 320.0, 600.0);

    for (name, &n) in [
        ("list", &list),
        ("card", &card),
        ("title", &title),
        ("badge", &badge),
        ("pill", &pill),
    ] {
        assert!(
            unsafe { nucss_engine::css_rare_is_none(n) },
            "{name} unexpectedly allocated RareCss"
        );
    }
    destroy_all(&[title, badge, pill, card, list]);
}

#[test]
fn paint_pending_held_reentrant_and_cleaned_on_destroy() {
    use std::cell::RefCell;

    thread_local! {
        static ALLOW: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
        static DELIVERED: RefCell<Vec<(usize, Vec<u8>)>> = const { RefCell::new(Vec::new()) };
        static REENTER_NODE: std::cell::Cell<*mut Node> = const { std::cell::Cell::new(std::ptr::null_mut()) };
    }

    unsafe extern "C" fn node_paint(n: *mut Node, bytes: *const u8, len: usize) -> bool {
        if !ALLOW.with(|a| a.get()) {
            return false;
        }
        let slice = unsafe { std::slice::from_raw_parts(bytes, len) }.to_vec();
        DELIVERED.with(|d| d.borrow_mut().push((n as usize, slice)));
        // Re-enter engine during painter callback to verify no RefCell borrow conflict.
        let other = REENTER_NODE.with(|r| r.replace(std::ptr::null_mut()));
        if !other.is_null() {
            set_class(other, "alt");
        }
        true
    }
    unsafe extern "C" fn noop_node(_: *mut Node) {}

    load_sheet(
        "
        .root { display: flex; flex-direction: column; }
        .box { width: 40px; height: 40px; background-color: #ff0000; }
        .alt { width: 40px; height: 40px; background-color: #00ff00; }
        ",
    );
    ALLOW.with(|a| a.set(false));
    DELIVERED.with(|d| d.borrow_mut().clear());
    nuc_set_node_painter(Some(node_paint), Some(noop_node), Some(noop_node));

    let root = css_view("root");
    let kept = css_view("box");
    let doomed = css_view("box");
    unsafe {
        NLAppendChild(root, kept);
        NLAppendChild(root, doomed);
    }
    solve_and_apply(root, 200.0, 200.0);

    // Painter returned false -> both nodes must be held in Engine::paint_pending.
    assert!(nucss_engine::pending_paint_nodes() >= 2);
    assert!(DELIVERED.with(|d| d.borrow().is_empty()));

    // Destroying a node with undelivered pending paint must clean Engine::paint_pending.
    let before_destroy = nucss_engine::pending_paint_nodes();
    unsafe { NLDestroy(doomed) };
    assert_eq!(nucss_engine::pending_paint_nodes(), before_destroy - 1);

    // Deliver held with re-entrancy into engine.
    let bystander = css_view("box");
    REENTER_NODE.with(|r| r.set(bystander));
    ALLOW.with(|a| a.set(true));
    nuc_deliver_held();
    assert!(DELIVERED.with(|d| d.borrow().iter().any(|(id, _)| *id == kept as usize)));

    nuc_set_node_painter(None, None, None);
    destroy_all(&[bystander, kept, root]);
    assert_eq!(nucss_engine::pending_paint_nodes(), 0);
}

#[test]
fn shared_paint_list_cow_with_percent_border_radius_isolates_siblings() {
    use std::cell::RefCell;

    thread_local! {
        static PAYLOADS: RefCell<Vec<(usize, Vec<u8>)>> = const { RefCell::new(Vec::new()) };
    }
    unsafe extern "C" fn record_paint(n: *mut Node, bytes: *const u8, len: usize) -> bool {
        let slice = unsafe { std::slice::from_raw_parts(bytes, len) }.to_vec();
        PAYLOADS.with(|p| p.borrow_mut().push((n as usize, slice)));
        true
    }
    unsafe extern "C" fn noop(_: *mut Node) {}

    load_sheet(
        "
        .root { display: flex; flex-direction: row; }
        .pill { border-radius: 50%; background-color: #123456; }
        .small { width: 20px; height: 20px; }
        .large { width: 100px; height: 100px; }
        ",
    );
    PAYLOADS.with(|p| p.borrow_mut().clear());
    nuc_set_node_painter(Some(record_paint), Some(noop), Some(noop));

    let root = css_view("root");
    let a = css_view("pill small");
    let b = css_view("pill large");
    unsafe {
        NLAppendChild(root, a);
        NLAppendChild(root, b);
    }
    solve_and_apply(root, 300.0, 200.0);

    let (bytes_a, bytes_b) = PAYLOADS.with(|p| {
        let map = p.borrow();
        let a_last = map
            .iter()
            .rev()
            .find(|(id, _)| *id == a as usize)
            .unwrap()
            .1
            .clone();
        let b_last = map
            .iter()
            .rev()
            .find(|(id, _)| *id == b as usize)
            .unwrap()
            .1
            .clone();
        (a_last, b_last)
    });
    // Different box sizes (20x20 vs 100x100) must produce different resolved 50% radii.
    assert_ne!(bytes_a, bytes_b);

    nuc_set_node_painter(None, None, None);
    destroy_all(&[a, b, root]);
}

#[test]
fn order_flag_toggles_cleanly_between_nonzero_and_zero() {
    load_sheet(
        "
        .row { display: flex; flex-direction: row; }
        .item { width: 50px; height: 20px; }
        .first { order: -1; }
        ",
    );
    let row = css_view("row");
    let a = css_view("item");
    let b = css_view("item first");
    unsafe {
        NLAppendChild(row, a);
        NLAppendChild(row, b);
    }
    solve_and_apply(row, 200.0, 100.0);
    assert_eq!(frame_of(b)[0], 0.0);
    assert_eq!(frame_of(a)[0], 50.0);

    set_class(b, "item");
    solve_and_apply(row, 200.0, 100.0);
    assert_eq!(frame_of(a)[0], 0.0);
    assert_eq!(frame_of(b)[0], 50.0);

    destroy_all(&[a, b, row]);
}

// ============================================================================
// Stage 2.4: Compact Node (MeasureState, YogaExtras, RareNode)
// ============================================================================

#[test]
fn min_content_without_measure_is_not_treated_as_measured_leaf() {
    unsafe extern "C" fn min_w(_: *mut c_void) -> f32 {
        50.0
    }
    unsafe extern "C" fn dummy_measure(
        _: *mut c_void,
        _: f32,
        _: std::ffi::c_int,
        _: f32,
        _: std::ffi::c_int,
    ) -> NLSize {
        NLSize {
            width: 80.0,
            height: 20.0,
        }
    }

    load_sheet(
        "
        .root { display: flex; flex-direction: column; align-items: flex-start; }
        .box { width: 40.25px; height: 20.25px; }
        ",
    );
    let root = css_view("root");
    let leaf = NLCreate(2.0);
    unsafe {
        nuc_node_set_element(leaf, VIEW);
        set_class(leaf, "box");
        NLSetFrameCallback(leaf, 1 as *mut c_void, Some(on_frame));
        // Setting min_content alone allocates MeasureState, but `has_measure()` must stay false!
        nuc_node_set_min_content(leaf, std::ptr::null_mut(), Some(min_w));
        NLAppendChild(root, leaf);
    }
    solve_and_apply(root, 200.0, 200.0);
    // Non-measured box rounds to nearest 0.5px at scale 2.0 (40.25 -> 40.5, wait: round(40.25*2)/2 = 40.5;
    // test with 40.1px where ceil -> 40.5 for measured text vs round -> 40.0 for non-measured box!).
    let mut w = 0.0f32;
    let mut h = 0.0f32;
    assert!(!unsafe { nuc_node_measure(leaf, 100.0, 1, f32::NAN, 0, &mut w, &mut h) });

    // Attach measure, verify it works, then detach measure while keeping min_content.
    unsafe { NLSetMeasureCallback(leaf, std::ptr::null_mut(), Some(dummy_measure)) };
    assert!(unsafe { nuc_node_measure(leaf, 100.0, 1, f32::NAN, 0, &mut w, &mut h) });
    assert_eq!((w, h), (80.0, 20.0));

    unsafe { NLSetMeasureCallback(leaf, std::ptr::null_mut(), None) };
    assert!(!unsafe { nuc_node_measure(leaf, 100.0, 1, f32::NAN, 0, &mut w, &mut h) });
    unsafe { nuc_node_set_min_content(leaf, std::ptr::null_mut(), None) };

    destroy_all(&[leaf, root]);
}

// ============================================================================
// Stage 3.1: Conditional scrollable_overflow_rect propagation + FINAL_HAS_OVERFLOW
// ============================================================================

const SCROLL: u16 = 3;
const SCROLL_CONTENT: u16 = 6;

fn css_scroll(class: &str) -> (*mut Node, *mut Node) {
    let scroller = NLCreate(1.0);
    let content = NLCreate(1.0);
    unsafe {
        nuc_node_set_element(scroller, SCROLL);
        nuc_node_set_class_name(scroller, class.as_ptr().cast(), class.len());
        NLSetFrameCallback(scroller, 1 as *mut c_void, Some(on_frame));
        nuc_node_set_element(content, SCROLL_CONTENT);
        NLSetFrameCallback(content, 1 as *mut c_void, Some(on_frame));
        NLAppendChild(scroller, content);
    }
    (scroller, content)
}

#[test]
fn overflow_toggle_hidden_to_visible_inside_scroll_view_invalidates_cached_child_overflow() {
    load_sheet(
        "
        .root { display: flex; flex-direction: column; width: 200px; height: 200px; }
        .scroll { width: 200px; height: 100px; overflow: scroll; }
        .wrap-hidden { width: 100px; height: 50px; overflow: hidden; }
        .wrap-visible { width: 100px; height: 50px; overflow: visible; }
        .inner { width: 80px; height: 40px; }
        .tall { width: 320px; height: 260px; flex-shrink: 0; }
        ",
    );
    let root = css_view("root");
    let (scroll, content) = css_scroll("scroll");
    let wrap = css_view("wrap-hidden");
    let inner = css_view("inner");
    let tall = css_view("tall");
    unsafe {
        NLAppendChild(inner, tall);
        NLAppendChild(wrap, inner);
        NLAppendChild(content, wrap);
        NLAppendChild(root, scroll);
    }

    // Initially `wrap` has `overflow: hidden`: `inner` and `tall` are laid out with
    // `needs_overflow = false`, so their final cache entries have `FINAL_HAS_OVERFLOW == 0`.
    solve_and_apply(root, 200.0, 200.0);
    assert_eq!(frame_of(content)[2..], [200.0, 100.0]);

    // Switch `wrap` to `overflow: visible`: `inner` and `tall` were NOT dirtied directly,
    // so only `FINAL_HAS_OVERFLOW` forces a cache miss and recomputes real overflow.
    set_class(wrap, "wrap-visible");
    solve_and_apply(root, 200.0, 200.0);
    assert_eq!(frame_of(content)[2..], [320.0, 260.0]);

    // Switch back to `overflow: hidden`: overflow is clipped again.
    set_class(wrap, "wrap-hidden");
    solve_and_apply(root, 200.0, 200.0);
    assert_eq!(frame_of(content)[2..], [200.0, 100.0]);

    destroy_all(&[tall, inner, wrap, content, scroll, root]);
}

#[test]
fn reparenting_cached_subtree_into_scroll_view_recomputes_overflow() {
    load_sheet(
        "
        .root { display: flex; flex-direction: column; width: 300px; height: 300px; }
        .holder { width: 200px; height: 100px; }
        .scroll { width: 200px; height: 100px; overflow: scroll; }
        .sub { width: 100px; height: 40px; }
        .wide { width: 420px; height: 280px; flex-shrink: 0; }
        ",
    );
    let root = css_view("root");
    let holder = css_view("holder");
    let (scroll, content) = css_scroll("scroll");
    let sub = css_view("sub");
    let wide = css_view("wide");
    unsafe {
        NLAppendChild(sub, wide);
        NLAppendChild(holder, sub);
        NLAppendChild(root, holder);
        NLAppendChild(root, scroll);
    }

    // Solve while `sub` is under a plain `View`: cached without overflow.
    solve_and_apply(root, 300.0, 300.0);
    assert_eq!(frame_of(content)[2..], [200.0, 100.0]);

    // Reparent `sub` into `ScrollViewContent`: `wide` was never dirtied, yet `FINAL_HAS_OVERFLOW`
    // misses and produces exact scroll content dimensions.
    unsafe {
        NLRemoveChild(holder, sub);
        NLAppendChild(content, sub);
    }
    solve_and_apply(root, 300.0, 300.0);
    assert_eq!(frame_of(content)[2..], [420.0, 280.0]);

    destroy_all(&[wide, sub, content, scroll, holder, root]);
}

#[test]
fn scroll_view_with_author_overflow_visible_still_computes_overflow() {
    load_sheet(
        "
        .root { display: flex; flex-direction: column; width: 200px; height: 200px; }
        /* In CSS Overflow 3, `overflow-x: visible` beside `overflow-y: hidden` scrolls on X
           even though neither axis declares `scroll`. */
        .scroll-vis-hid { width: 150px; height: 80px; overflow-x: visible; overflow-y: hidden; }
        .child { width: 280px; height: 210px; flex-shrink: 0; }
        ",
    );
    let root = css_view("root");
    let (scroll, content) = css_scroll("scroll-vis-hid");
    let child = css_view("child");
    unsafe {
        NLAppendChild(content, child);
        NLAppendChild(root, scroll);
    }

    solve_and_apply(root, 200.0, 200.0);
    assert_eq!(frame_of(content)[2..], [280.0, 80.0]);

    destroy_all(&[child, content, scroll, root]);
}

#[test]
fn rtl_scroll_view_overflow_and_owned_hoisted_oof() {
    load_sheet(
        "
        .root { width: 300px; height: 200px; }
        .scroll {
            position: relative;
            direction: rtl;
            display: flex;
            flex-direction: row;
            width: 200px;
            height: 80px;
            overflow: scroll;
        }
        .item { flex-shrink: 0; width: 100px; height: 60px; }
        .oof { position: absolute; right: 250px; top: 10px; width: 100px; height: 40px; }
        ",
    );
    let root = css_view("root");
    let (scroll, content) = css_scroll("scroll");
    let i1 = css_view("item");
    let i2 = css_view("item");
    let oof = css_view("oof");
    unsafe {
        // `oof` is nested inside `i1`, hoisted to its containing block `scroll` (RTL).
        // `right: 250px; width: 100px` places it at x = 200 - 250 - 100 = -150 in `scroll`
        // => extends RTL overflow to 350px!
        NLAppendChild(i1, oof);
        NLAppendChild(content, i1);
        NLAppendChild(content, i2);
        NLAppendChild(root, scroll);
    }

    solve_and_apply(root, 300.0, 200.0);
    assert_eq!(frame_of(content)[2], 350.0);
    // In RTL with scroll_width = 150, i1 shifts from [100..200] to [250..350].
    assert_eq!(frame_of(i1)[0], 250.0);

    // Removing the hoisted OOF shrinks RTL content width back to 200px (2 * 100px).
    unsafe { NLRemoveChild(i1, oof) };
    solve_and_apply(root, 300.0, 200.0);
    assert_eq!(frame_of(content)[2], 200.0);
    assert_eq!(frame_of(i1)[0], 100.0);

    destroy_all(&[oof, i2, i1, content, scroll, root]);
}

#[test]
fn overflow_clip_and_hidden_block_inflow_but_bubbling_oof_still_overflows_scroll_view() {
    load_sheet(
        "
        .root { width: 300px; height: 300px; }
        .scroll { position: relative; width: 200px; height: 100px; overflow: scroll; }
        .clip-box { width: 100px; height: 50px; overflow: clip; }
        .hidden-box { width: 100px; height: 50px; overflow: hidden; }
        .nested-scroll { width: 100px; height: 50px; overflow: scroll; }
        .big-inflow { width: 500px; height: 400px; flex-shrink: 0; }
        .bubbled-oof { position: absolute; left: 320px; top: 180px; width: 80px; height: 70px; }
        ",
    );
    let root = css_view("root");
    let (scroll, content) = css_scroll("scroll");
    let clip_box = css_view("clip-box");
    let clip_big = css_view("big-inflow");
    let nested_scroll = css_view("nested-scroll");
    let nested_big = css_view("big-inflow");
    let hidden_box = css_view("hidden-box");
    let hidden_big = css_view("big-inflow");
    // `hidden_box` is `position: static`, so `bubbled_oof` bubbles out to `scroll`!
    let bubbled_oof = css_view("bubbled-oof");
    unsafe {
        NLAppendChild(clip_box, clip_big);
        NLAppendChild(nested_scroll, nested_big);
        NLAppendChild(hidden_box, hidden_big);
        NLAppendChild(hidden_box, bubbled_oof);
        NLAppendChild(content, clip_box);
        NLAppendChild(content, nested_scroll);
        NLAppendChild(content, hidden_box);
        NLAppendChild(root, scroll);
    }

    solve_and_apply(root, 300.0, 300.0);
    // In-flow 500x400 children inside clip / nested-scroll / hidden are clipped (do not expand to 500x400),
    // while `bubbled_oof` (left: 320 + width: 80 = 400, top: 180 + height: 70 = 250) DOES expand `scroll`!
    assert_eq!(frame_of(content)[2..], [400.0, 250.0]);

    // Remove the bubbled OOF: content shrinks back to 3 stacked 50px boxes (200 x 150).
    unsafe { NLRemoveChild(hidden_box, bubbled_oof) };
    solve_and_apply(root, 300.0, 300.0);
    assert_eq!(frame_of(content)[2..], [200.0, 150.0]);

    destroy_all(&[
        bubbled_oof,
        hidden_big,
        hidden_box,
        nested_big,
        nested_scroll,
        clip_big,
        clip_box,
        content,
        scroll,
        root,
    ]);
}

#[test]
fn nitroui_layout_prop_scroll_view_computes_overflow() {
    const POINT: i32 = 0;
    let root = NLCreate(1.0);
    let scroller = NLCreate(1.0);
    let content = NLCreate(1.0);
    let tall = NLCreate(1.0);
    unsafe {
        nuc_node_set_element(content, SCROLL_CONTENT);
        NLSetWidth(scroller, 200.0, POINT);
        NLSetHeight(scroller, 100.0, POINT);
        NLSetWidth(tall, 350.0, POINT);
        NLSetHeight(tall, 275.0, POINT);
        NLSetFlexShrink(tall, 0.0);
        NLAppendChild(content, tall);
        NLAppendChild(scroller, content);
        NLAppendChild(root, scroller);
    }

    solve_and_apply(root, 200.0, 500.0);
    assert_eq!(frame_of(content)[2..], [350.0, 275.0]);

    destroy_all(&[tall, content, scroller, root]);
}

// ============================================================================
// Stage 3.2: Skipping redundant PerformLayout leaf measure when !needs_overflow
// ============================================================================

#[test]
fn nowrap_text_inside_scroll_view_still_measures_and_expands_scroll_content_width() {
    use std::cell::Cell;
    use std::ffi::c_int;

    const TEXT: u16 = 2;

    thread_local! {
        static CALLS: Cell<usize> = const { Cell::new(0) };
    }

    unsafe extern "C" fn measure_wide_line(
        _: *mut c_void,
        w: f32,
        wm: c_int,
        _: f32,
        _: c_int,
    ) -> NLSize {
        CALLS.with(|c| c.set(c.get() + 1));
        // Natural single-line text is 420px wide x 20px tall; when constrained to a narrower width
        // without nowrap it would wrap, but `white-space: nowrap` calls measure with Undefined width.
        let width = match wm {
            1 => w,
            2 => 420.0f32.min(w),
            _ => 420.0,
        };
        NLSize {
            width,
            height: 20.0,
        }
    }

    load_sheet(
        "
        .root { width: 200px; height: 200px; }
        .scroll { width: 150px; height: 80px; overflow: scroll; }
        .box { width: 100px; height: 20px; }
        .line { white-space: nowrap; width: 100px; height: 20px; }
        ",
    );

    CALLS.with(|c| c.set(0));
    let root = css_view("root");
    let (scroll, content) = css_scroll("scroll");
    let text = NLCreate(1.0);
    unsafe {
        nuc_node_set_element(text, TEXT);
        set_class(text, "line");
        NLSetFrameCallback(text, 1 as *mut c_void, Some(on_frame));
        NLSetMeasureCallback(text, std::ptr::null_mut(), Some(measure_wide_line));
        NLAppendChild(content, text);
        NLAppendChild(root, scroll);
    }

    solve_and_apply(root, 200.0, 200.0);
    // Because `text` is inside `ScrollView`, `needs_overflow == true` forces `PerformLayout` to
    // call `measure_function` even though width & height are known (`100 x 20`), expanding content.
    assert!(CALLS.with(Cell::get) >= 1);
    assert_eq!(frame_of(text)[2..], [100.0, 20.0]);
    // Note: `nowrap` returns `known.width.unwrap_or(420.0)` when `known.width` is `Some`,
    // whereas `PerformLayout` passes `known = Size::NONE`, so `measured_size.width = 420.0`!
    assert_eq!(frame_of(content)[2], 420.0);

    destroy_all(&[text, content, scroll, root]);
}

#[test]
fn skipped_perform_layout_measure_preserves_subsequent_compatible_measurements() {
    use std::cell::Cell;
    use std::ffi::c_int;

    const TEXT: u16 = 2;

    thread_local! {
        static CALLS: Cell<usize> = const { Cell::new(0) };
    }

    // Words of 30 x 20 px, wrapped to width.
    unsafe extern "C" fn measure_wrapped(
        _: *mut c_void,
        w: f32,
        wm: c_int,
        h: f32,
        hm: c_int,
    ) -> NLSize {
        CALLS.with(|c| c.set(c.get() + 1));
        let words = 6.0f32;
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

    load_sheet(
        "
        .root { display: flex; flex-direction: column; }
        .narrow { display: flex; flex-direction: column; width: 120px; }
        .tight { display: flex; flex-direction: column; width: 90px; }
        .text { font-size: 16px; }
        ",
    );

    CALLS.with(|c| c.set(0));
    let root = css_view("root");
    let wrap = css_view("narrow");
    let text = NLCreate(1.0);
    unsafe {
        nuc_node_set_element(text, TEXT);
        set_class(text, "text");
        NLSetFrameCallback(text, 1 as *mut c_void, Some(on_frame));
        NLSetMeasureCallback(text, std::ptr::null_mut(), Some(measure_wrapped));
        NLAppendChild(wrap, text);
        NLAppendChild(root, wrap);
    }

    // Solve 1 at width 120 (4 words/line -> 2 lines = 40px):
    // `ComputeSize` measures once; `PerformLayout` skips the redundant 2nd measure (!needs_overflow).
    solve_and_apply(root, 300.0, 300.0);
    assert_eq!(frame_of(text)[2..], [120.0, 40.0]);
    assert_eq!(CALLS.with(Cell::get), 1);

    // Solve 2 at tighter width 90 (3 words/line -> 2 lines = 40px):
    // Previous measurement (`Exactly 120`) is incompatible with `Exactly 90`, so it measures fresh
    // and produces exact wrapped height 40px without any stale cache pollution.
    set_class(wrap, "tight");
    solve_and_apply(root, 300.0, 300.0);
    assert_eq!(frame_of(text)[2..], [90.0, 40.0]);
    assert_eq!(CALLS.with(Cell::get), 2);

    // Solve 3 back to width 120: `compatible()` reuses the earlier `Exactly 120` measurement
    // stored in `MeasureState` without calling the native callback again!
    set_class(wrap, "narrow");
    solve_and_apply(root, 300.0, 300.0);
    assert_eq!(frame_of(text)[2..], [120.0, 40.0]);
    assert_eq!(CALLS.with(Cell::get), 2);

    destroy_all(&[text, wrap, root]);
}

#[test]
fn removing_absent_attribute_does_not_allocate_rare_css() {
    load_sheet(".box { width: 40px; height: 20px; }");
    let root = css_view("box");
    solve_and_apply(root, 200.0, 200.0);
    assert!(unsafe { nucss_engine::css_rare_is_none(root) });

    // Host routinely clears optional aria-/data- attributes with NULL even when unset.
    let attr = b"aria-label";
    unsafe { nuc_node_set_attribute(root, attr.as_ptr().cast(), attr.len(), std::ptr::null(), 0) };
    assert!(
        unsafe { nucss_engine::css_rare_is_none(root) },
        "clearing an unset attribute must not allocate RareCss"
    );

    destroy_all(&[root]);
}

#[test]
fn stylesheet_switch_simple_to_complex_matches_ancestor_selectors() {
    load_sheet(
        "
        .parent { display: flex; flex-direction: column; width: 200px; }
        .child { width: 50px; height: 20px; }
        ",
    );
    let parent = css_view("parent");
    let child = css_view("child");
    unsafe { NLAppendChild(parent, child) };
    solve_and_apply(parent, 200.0, 200.0);
    assert_eq!(frame_of(child)[2..], [50.0, 20.0]);

    // Reload with a complex ancestor selector after the initial simple-only walk skipped bloom.
    load_sheet(
        "
        .parent { display: flex; flex-direction: column; width: 200px; }
        .parent .child { width: 120px; height: 30px; }
        ",
    );
    solve_and_apply(parent, 200.0, 200.0);
    assert_eq!(frame_of(child)[2..], [120.0, 30.0]);

    destroy_all(&[child, parent]);
}

// ============================================================================
// P0.2: FLAG_FINAL_PARENT_H_FREE (parent_size.height independence on known-size PerformLayout)
// ============================================================================

#[test]
fn parent_height_free_reuses_props_card_and_misses_on_percent_or_calc_height() {
    use std::cell::Cell;
    use std::ffi::c_int;

    const POINT: i32 = 0;
    thread_local! {
        static CARD_MEASURES: Cell<usize> = const { Cell::new(0) };
    }
    unsafe extern "C" fn measure_card_label(
        _: *mut c_void,
        w: f32,
        wm: c_int,
        _: f32,
        _: c_int,
    ) -> NLSize {
        CARD_MEASURES.with(|c| c.set(c.get() + 1));
        let width = match wm {
            1 => w,
            2 => 100.0_f32.min(w),
            _ => 100.0,
        };
        NLSize { width, height: 24.0 }
    }

    // 1. Non-CSS props list (auto-height column) grows when a card is appended:
    //    existing cards receive a new `parent_size.height` in PerformLayout but must keep exact
    //    geometry and reuse their final cache entry without re-measuring.
    let list = NLCreate(1.0);
    let card1 = NLCreate(1.0);
    let lbl1 = NLCreate(1.0);
    let card2 = NLCreate(1.0);
    let box2 = NLCreate(1.0);
    unsafe {
        NLSetFlexDirection(list, 0); // Column
        NLSetWidth(list, 300.0, POINT);
        NLSetFlexDirection(card1, 1); // Row
        NLSetPadding(card1, 2, 10.0, POINT);
        NLSetPadding(card1, 3, 10.0, POINT);
        NLSetMeasureCallback(lbl1, std::ptr::null_mut(), Some(measure_card_label));
        NLAppendChild(card1, lbl1);
        NLAppendChild(list, card1);

        NLSetFlexDirection(card2, 1);
        NLSetHeight(box2, 80.0, POINT);
        NLSetWidth(box2, 100.0, POINT);
        NLAppendChild(card2, box2);
    }
    CARD_MEASURES.with(|c| c.set(0));
    solve_and_apply(list, 300.0, f32::NAN);
    assert_eq!(frame_of(card1), [0.0, 0.0, 300.0, 44.0]);
    let measures_initial = CARD_MEASURES.with(Cell::get);

    // Append card2 -> `list` height grows from 44 -> 124 (parent_size.height of card1 changes!).
    unsafe { NLAppendChild(list, card2) };
    solve_and_apply(list, 300.0, f32::NAN);
    assert_eq!(frame_of(card1), [0.0, 0.0, 300.0, 44.0]);
    assert_eq!(frame_of(card2), [0.0, 44.0, 300.0, 80.0]);
    assert_eq!(
        CARD_MEASURES.with(Cell::get),
        measures_initial,
        "untouched props card must reuse its cached layout when parent height grows"
    );
    destroy_all(&[box2, card2, lbl1, card1, list]);

    // 2. Children with height/min-height/max-height using `%` or `calc()` MUST NOT ignore
    //    `parent_size.height` when their container resizes vertically.
    load_sheet(
        "
        .parent-a { display: flex; flex-direction: column; width: 200px; height: 200px; }
        .parent-b { display: flex; flex-direction: column; width: 200px; height: 400px; }
        .h-pct { height: 50%; flex-shrink: 0; }
        .min-pct { min-height: 50%; flex-shrink: 0; }
        .max-pct { height: 300px; max-height: 50%; flex-shrink: 0; }
        .calc-pct { height: calc(50% + 4px); flex-shrink: 0; }
        ",
    );
    for (cls, h_at_200, h_at_400) in [
        ("h-pct", 100.0, 200.0),
        ("min-pct", 100.0, 200.0),
        ("max-pct", 100.0, 200.0),
        ("calc-pct", 104.0, 204.0),
    ] {
        let parent = css_view("parent-a");
        let child = css_view(cls);
        unsafe { NLAppendChild(parent, child) };
        solve_and_apply(parent, 200.0, 500.0);
        assert_eq!(frame_of(child)[3], h_at_200, "{cls} at parent height 200");

        set_class(parent, "parent-b");
        solve_and_apply(parent, 200.0, 500.0);
        assert_eq!(frame_of(child)[3], h_at_400, "{cls} at parent height 400");
        destroy_all(&[child, parent]);
    }
}

#[test]
fn parent_height_free_disabled_when_subtree_bubbles_position_fixed() {
    // M2: A subtree that bubbles a `position: fixed` candidate produces non-empty `oof_candidates`
    // and must NOT set `FLAG_FINAL_PARENT_H_FREE`, so resizing the viewport / parent height
    // repositions the fixed child accurately even when the wrapper's own box stays fixed-size.
    load_sheet(
        "
        .root { display: flex; flex-direction: column; width: 300px; }
        .wrap { display: flex; flex-direction: column; width: 300px; height: 100px; flex-shrink: 0; }
        .fixed { position: fixed; left: 0; bottom: 0; width: 100%; height: 20px; }
        ",
    );
    let root = css_view("root");
    let wrap = css_view("wrap");
    let fixed = css_view("fixed");
    unsafe {
        NLAppendChild(wrap, fixed);
        NLAppendChild(root, wrap);
    }

    solve_and_apply(root, 300.0, 400.0);
    assert_eq!(frame_of(wrap), [0.0, 0.0, 300.0, 100.0]);
    assert_eq!(frame_of(fixed), [0.0, 380.0, 300.0, 20.0]);

    // Grow viewport height from 400 -> 600: `wrap` still gets known 300x100, only parent height
    // changes; `fixed` must move to y = 580.
    solve_and_apply(root, 300.0, 600.0);
    assert_eq!(frame_of(wrap), [0.0, 0.0, 300.0, 100.0]);
    assert_eq!(frame_of(fixed), [0.0, 580.0, 300.0, 20.0]);

    destroy_all(&[fixed, wrap, root]);
}

// ============================================================================
// P0.4: Known-size PerformLayout leaf bypass outside overflow
// ============================================================================

#[test]
fn leaf_cache_bypass_preserves_box_model_collapse_scroll_hoisted_and_hidden() {
    load_sheet(
        "
        .root { display: flex; flex-direction: column; width: 300px; }
        .leaf-box { width: 40px; height: 20px; padding: 5px; border: 2px solid #000; min-width: 60px; max-height: 50px; }
        .leaf-ar { width: 80px; aspect-ratio: 2; }
        .leaf-hidden { display: none; width: 40px; height: 40px; }
        .blk { display: block; width: 200px; }
        .b1 { display: block; height: 20px; margin-bottom: 10px; }
        .empty-collapse { display: block; margin-top: 30px; margin-bottom: 15px; }
        .b2 { display: block; height: 20px; margin-top: 12px; }
        .scroll { width: 120px; height: 60px; overflow: scroll; }
        .cb { position: relative; width: 100px; height: 50px; }
        .abs { position: absolute; left: 5px; top: 5px; width: 20px; height: 20px; }
        ",
    );

    let root = css_view("root");
    let leaf_box = css_view("leaf-box");
    let leaf_ar = css_view("leaf-ar");
    let leaf_hidden = css_view("leaf-hidden");

    // Block collapse-through empty leaf.
    let blk = css_view("blk");
    let b1 = css_view("b1");
    let empty_collapse = css_view("empty-collapse");
    let b2 = css_view("b2");

    // Empty ScrollView (layout_children().is_empty(), but scroll_content().is_some()).
    let (empty_scroll, empty_content) = css_scroll("scroll");

    // Container that initially holds a hoisted OOF child and later becomes a leaf.
    let cb = css_view("cb");
    let abs = css_view("abs");

    unsafe {
        NLAppendChild(blk, b1);
        NLAppendChild(blk, empty_collapse);
        NLAppendChild(blk, b2);
        NLAppendChild(cb, abs);
        NLAppendChild(root, leaf_box);
        NLAppendChild(root, leaf_ar);
        NLAppendChild(root, leaf_hidden);
        NLAppendChild(root, blk);
        NLAppendChild(root, empty_scroll);
        NLAppendChild(root, cb);
    }

    solve_and_apply(root, 300.0, 500.0);
    // content-box min-width 60 + padding 10 + border 4 = 74; height 20 + 10 + 4 = 34.
    assert_eq!(frame_of(leaf_box)[2..], [74.0, 34.0]);
    assert_eq!(frame_of(leaf_ar)[2..], [80.0, 40.0]);
    assert_eq!(frame_of(leaf_hidden)[2..], [0.0, 0.0]);
    // Block margin collapse through `empty_collapse`: 20 + max(10, 30, 15, 12) + 20 = 70.
    assert_eq!(frame_of(b2)[1], 50.0);
    assert_eq!(frame_of(blk)[3], 70.0);
    assert_eq!(frame_of(empty_content)[2..], [120.0, 60.0]);
    assert_eq!(frame_of(abs), [5.0, 5.0, 20.0, 20.0]);

    // Remove `abs` so `cb` becomes a known-size leaf with stale `hoisted`: must still clear `hoisted`!
    unsafe { NLRemoveChild(cb, abs) };
    solve_and_apply(root, 300.0, 500.0);
    assert_eq!(frame_of(cb)[2..], [100.0, 50.0]);

    // Toggle `leaf_box` to `display: none` and back: must zero out and restore.
    set_class(leaf_box, "leaf-hidden");
    solve_and_apply(root, 300.0, 500.0);
    assert_eq!(frame_of(leaf_box)[2..], [0.0, 0.0]);

    set_class(leaf_box, "leaf-box");
    solve_and_apply(root, 300.0, 500.0);
    assert_eq!(frame_of(leaf_box)[2..], [74.0, 34.0]);

    destroy_all(&[
        abs,
        cb,
        empty_content,
        empty_scroll,
        b2,
        empty_collapse,
        b1,
        blk,
        leaf_hidden,
        leaf_ar,
        leaf_box,
        root,
    ]);
}
