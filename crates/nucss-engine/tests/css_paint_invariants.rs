//! Regression tests for CSS matching, paint caching, direct delivery, resize notifications,
//! and style sharing invariants.

#![allow(unsafe_code)]

use std::cell::RefCell;
use std::ffi::{c_int, c_void};

use css_paint::StyleValue;
use css_schema::StyleProp;
use nucss_engine::Node;
use nucss_engine::css_ffi::*;
use nucss_engine::ffi::*;

const VIEW: u16 = 1;
#[allow(dead_code)]
const TEXT: u16 = 2;

type Batch = (usize, Vec<(StyleProp, StyleValue)>);

thread_local! {
    static PAINTED: RefCell<Vec<Batch>> = const { RefCell::new(Vec::new()) };
    static RESIZED: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
}

unsafe extern "C" fn paint_cb(owner: *mut c_void, bytes: *const u8, len: usize) {
    let records = css_paint::decode(unsafe { std::slice::from_raw_parts(bytes, len) }).unwrap();
    PAINTED.with(|p| p.borrow_mut().push((owner as usize, records)));
}

unsafe extern "C" fn resized_cb(owner: *mut c_void) {
    RESIZED.with(|r| r.borrow_mut().push(owner as usize));
}

unsafe extern "C" fn text_changed_cb(_owner: *mut c_void) {}

unsafe extern "C" fn on_frame(_: *mut c_void, _: f32, _: f32, _: f32, _: f32) {}

#[allow(dead_code)]
unsafe extern "C" fn measure_cb(_: *mut c_void, _: f32, _: c_int, _: f32, _: c_int) -> NLSize {
    NLSize {
        width: 40.0,
        height: 16.0,
    }
}

fn setup(css: &str) {
    nuc_set_painter(Some(paint_cb), Some(resized_cb), Some(text_changed_cb));
    let compiled = css_compiler::compile(&[("app.css", css)]).unwrap_or_else(|e| panic!("{e:?}"));
    let bytes = postcard::to_allocvec(&compiled.sheet).unwrap();
    assert_eq!(
        unsafe { nuc_set_stylesheet(bytes.as_ptr(), bytes.len()) },
        0
    );
    take_painted();
}

fn node(element: u16, class: &str, owner: usize) -> *mut Node {
    let n = NLCreate(1.0);
    unsafe {
        nuc_node_set_element(n, element);
        nuc_node_set_class_name(n, class.as_ptr().cast(), class.len());
        NLSetFrameCallback(n, owner as *mut c_void, Some(on_frame));
    }
    n
}

#[allow(dead_code)]
fn text(class: &str, owner: usize) -> *mut Node {
    let n = node(TEXT, class, owner);
    unsafe { NLSetMeasureCallback(n, owner as *mut c_void, Some(measure_cb)) };
    n
}

fn add(parent: *mut Node, children: &[*mut Node]) {
    for c in children {
        unsafe { NLAppendChild(parent, *c) };
    }
}

fn solve(root: *mut Node, w: f32, h: f32) {
    unsafe {
        NLSolve(root, w, h);
        NLApplyLayout(root);
    }
}

fn take_painted() -> Vec<Batch> {
    RESIZED.with(|r| r.borrow_mut().clear());
    PAINTED.with(|p| std::mem::take(&mut *p.borrow_mut()))
}

#[allow(dead_code)]
fn take_resized() -> Vec<usize> {
    RESIZED.with(|r| std::mem::take(&mut *r.borrow_mut()))
}

fn rgba(r: u8, g: u8, b: u8) -> StyleValue {
    StyleValue::Rgba { r, g, b, a: 255 }
}

fn prop_of(painted: &[Batch], owner: usize, prop: StyleProp) -> Option<StyleValue> {
    painted
        .iter()
        .filter(|(o, _)| *o == owner)
        .flat_map(|(_, r)| r.iter())
        .rev()
        .find(|(p, _)| *p == prop)
        .map(|(_, v)| v.clone())
}

#[test]
fn is_where_indexing_and_two_bit_bloom_no_false_sibling_index() {
    setup(
        "
        :where(.a.b) { background-color: #110000; }
        :is(.x, .y.z) { background-color: #220000; }
        :is(.p, .q):where(.c) { background-color: #330000; }
        :is(.m, *) { opacity: 0.9; }
        :is(.par > .kid, .alt) { background-color: #440000; }
        .sl-types > View:last-of-type { background-color: #550000; }
        ",
    );

    let root = node(VIEW, "par bn-col", 1);
    let n_ab = node(VIEW, "a b", 2);
    let n_yz = node(VIEW, "y z", 3);
    let n_qc = node(VIEW, "q c", 4);
    let n_kid = node(VIEW, "kid", 5);
    let n_alt = node(VIEW, "alt", 6);
    let n_plain = node(VIEW, "plain", 7);
    add(root, &[n_ab, n_yz, n_qc, n_kid, n_alt, n_plain]);
    solve(root, 300.0, 300.0);
    let painted = take_painted();

    assert_eq!(
        prop_of(&painted, 2, StyleProp::BackgroundColor),
        Some(rgba(0x11, 0, 0))
    );
    assert_eq!(
        prop_of(&painted, 3, StyleProp::BackgroundColor),
        Some(rgba(0x22, 0, 0))
    );
    assert_eq!(
        prop_of(&painted, 4, StyleProp::BackgroundColor),
        Some(rgba(0x33, 0, 0))
    );
    assert_eq!(
        prop_of(&painted, 5, StyleProp::BackgroundColor),
        Some(rgba(0x44, 0, 0))
    );
    assert_eq!(
        prop_of(&painted, 6, StyleProp::BackgroundColor),
        Some(rgba(0x44, 0, 0))
    );
    assert_eq!(prop_of(&painted, 7, StyleProp::BackgroundColor), None);
    assert_eq!(
        prop_of(&painted, 7, StyleProp::Opacity),
        Some(StyleValue::Number(0.9))
    );
    // `.sl-types > View:last-of-type` must not build any SiblingIndex under `.bn-col`.
    assert_eq!(nucss_engine::registry_sizes()[4], 0);
}

#[test]
fn take_style_refreshes_css_node_clearing_stale_effective() {
    const POINT: c_int = 0;
    setup(
        "
        .col { display: flex; flex-direction: column; width: 300px; height: 200px; }
        .stretched { height: 50px; aspect-ratio: 2; }
        ",
    );

    let root = node(VIEW, "col", 1);
    // Start as a non-CSS child with RN `aspectRatio` semantics (main = height = 50 -> cross = 100,
    // `effective` overrides `align_self` to `flex-start` so it is not stretched to 300).
    let child = NLCreate(1.0);
    unsafe {
        NLSetHeight(child, 50.0, POINT);
        NLSetAspectRatio(child, 2.0);
        NLSetFrameCallback(child, 2 as *mut c_void, Some(on_frame));
    }
    add(root, &[child]);
    solve(root, 300.0, 200.0);
    let before = unsafe { NLGetFrame(child) };
    assert_eq!(before.height, 50.0);
    assert_eq!(before.width, 100.0);

    // Transition the child to a CSS node (now `NON_CSS_ATTACHED` drops to 0).
    // `take_style` must still clear `effective` via `node::refresh(n)` so CSS stretch applies.
    let cls = "stretched";
    unsafe {
        nuc_node_set_element(child, VIEW);
        nuc_node_set_class_name(child, cls.as_ptr().cast(), cls.len());
    }
    solve(root, 300.0, 200.0);
    let after = unsafe { NLGetFrame(child) };
    assert_eq!(after.height, 50.0);
    assert_eq!(after.width, 300.0);
}

#[test]
fn compute_visual_early_exit_respects_parent_own_and_behaviour() {
    setup(
        "
        .parent-bg { background-color: #123456; }
        .layout-only { display: flex; padding: 4px; }
        .inh-bg { background-color: inherit; }
        .hidden-parent { visibility: hidden; pointer-events: none; }
        .deco-parent { text-decoration-line: underline; color: #aa0000; }
        ",
    );

    // 1. Parent with `background-color` -> layout-only box child -> grandchild with `background-color: inherit`.
    // The layout-only child must clear `own` to `None`, so the grandchild does NOT inherit the grandparent's background.
    let root = node(VIEW, "", 1);
    let p_bg = node(VIEW, "parent-bg", 2);
    let mid = node(VIEW, "layout-only", 3);
    let grand = node(VIEW, "inh-bg", 4);
    add(mid, &[grand]);
    add(p_bg, &[mid]);

    // 2. Parent with `visibility: hidden; pointer-events: none` -> layout-only box child must still emit them.
    let p_hid = node(VIEW, "hidden-parent", 5);
    let hid_child = node(VIEW, "layout-only", 6);
    add(p_hid, &[hid_child]);

    // 3. Parent with `text-decoration-line: underline; color: #aa0000` -> layout-only box child -> text grandchild
    // must inherit `text-decoration-line` and `text-decoration-color: #aa0000`.
    let p_deco = node(VIEW, "deco-parent", 7);
    let deco_mid = node(VIEW, "layout-only", 8);
    let deco_txt = text("", 9);
    add(deco_mid, &[deco_txt]);
    add(p_deco, &[deco_mid]);

    add(root, &[p_bg, p_hid, p_deco]);
    solve(root, 300.0, 300.0);
    let painted = take_painted();

    assert_eq!(
        prop_of(&painted, 2, StyleProp::BackgroundColor),
        Some(rgba(0x12, 0x34, 0x56))
    );
    assert_eq!(prop_of(&painted, 3, StyleProp::BackgroundColor), None);
    assert_eq!(prop_of(&painted, 4, StyleProp::BackgroundColor), None);
    assert!(prop_of(&painted, 6, StyleProp::Visibility).is_some());
    assert!(prop_of(&painted, 6, StyleProp::PointerEvents).is_some());
    assert!(prop_of(&painted, 9, StyleProp::TextDecorationLine).is_some());
    assert_eq!(
        prop_of(&painted, 9, StyleProp::TextDecorationColor),
        Some(rgba(0xaa, 0x00, 0x00))
    );
}

#[test]
fn radii_fixed_unclamped_and_clamped_bit_exact() {
    let compiled =
        css_compiler::compile(&[("r.css", ".r { border-radius: 12px; }")]).unwrap();
    let decls: Vec<css_schema::Style> = compiled.sheet.rules[0]
        .decls
        .iter()
        .filter_map(|d| d.known().cloned())
        .collect();
    let parent = css_paint::Inherited::root(16.0);
    let env = css_paint::PaintEnv {
        lens: css_values::Lens::rf(16.0),
    };
    let spec = css_paint::radii_spec(&decls, &parent, &env);
    let css_paint::RadiiSpec::Fixed { raw, min_w, min_h } = &spec else {
        panic!("expected RadiiSpec::Fixed");
    };
    assert_eq!((*min_w, *min_h), (24.0, 24.0));
    assert!(spec.is_unclamped((100.0, 40.0)));
    assert!(spec.is_unclamped((24.0, 24.0)));
    assert!(!spec.is_unclamped((16.0, 16.0)));
    assert!(!spec.is_unclamped((100.0, 10.0)));
    assert!(!spec.is_unclamped((f32::NAN, 40.0)));
    assert!(!spec.is_unclamped((-5.0, 40.0)));

    for size in [
        (100.0, 40.0),
        (24.0, 24.0),
        (16.0, 16.0),
        (100.0, 10.0),
        (0.0, 0.0),
        (f32::NAN, 20.0),
        (-5.0, 20.0),
    ] {
        let fast = css_paint::RadiiSpec::resolve_fixed(raw, size);
        let full = css_paint::radii_for_size(&decls, &parent, &env, size);
        assert_eq!(fast, full, "radii mismatch at size {size:?}");
    }
}

#[test]
fn radii_percent_and_calc_follow_resize() {
    const POINT: c_int = 0;
    setup(
        "
        .pill { border-radius: 50%; background-color: #ffffff; }
        .calc-r { border-radius: calc(10% + 4px); background-color: #eeeeee; }
        ",
    );
    let root = node(VIEW, "", 1);
    let p1 = node(VIEW, "pill", 2);
    let p2 = node(VIEW, "pill", 3);
    let c1 = node(VIEW, "calc-r", 4);
    unsafe {
        NLSetWidth(p1, 40.0, POINT);
        NLSetHeight(p1, 40.0, POINT);
        NLSetWidth(p2, 40.0, POINT);
        NLSetHeight(p2, 40.0, POINT);
        NLSetWidth(c1, 100.0, POINT);
        NLSetHeight(c1, 60.0, POINT);
    }
    add(root, &[p1, p2, c1]);
    solve(root, 300.0, 300.0);
    let first = take_painted();
    assert_eq!(
        prop_of(&first, 2, StyleProp::BorderTopLeftRadius),
        Some(StyleValue::Number(20.0))
    );
    assert_eq!(
        prop_of(&first, 3, StyleProp::BorderTopLeftRadius),
        Some(StyleValue::Number(20.0))
    );
    assert_eq!(
        prop_of(&first, 4, StyleProp::BorderTopLeftRadius),
        Some(StyleValue::Pair(14.0, 10.0))
    );

    // Resize p2 and c1; cached radii for p1's size must not bleed into p2.
    unsafe {
        NLSetWidth(p2, 80.0, POINT);
        NLSetHeight(p2, 80.0, POINT);
        NLSetWidth(c1, 200.0, POINT);
        NLSetHeight(c1, 60.0, POINT);
    }
    solve(root, 300.0, 300.0);
    let second = take_painted();
    assert_eq!(
        prop_of(&second, 3, StyleProp::BorderTopLeftRadius),
        Some(StyleValue::Number(40.0))
    );
    assert_eq!(
        prop_of(&second, 4, StyleProp::BorderTopLeftRadius),
        Some(StyleValue::Pair(24.0, 10.0))
    );
}

#[test]
fn box_needs_all_geom_cache_invalidates_on_padding_border_clips_and_size() {
    const POINT: c_int = 0;
    setup(
        "
        .grad {
            width: 100px;
            height: 60px;
            background-image: linear-gradient(90deg, #ff0000, #0000ff);
            background-origin: content-box;
        }
        ",
    );
    let root = node(VIEW, "", 1);
    let a = node(VIEW, "grad", 2);
    let b = node(VIEW, "grad", 3);
    add(root, &[a, b]);
    solve(root, 300.0, 300.0);
    let first = take_painted();
    let img_a = prop_of(&first, 2, StyleProp::BackgroundImage).expect("a gradient");
    let img_b = prop_of(&first, 3, StyleProp::BackgroundImage).expect("b gradient");
    assert_eq!(img_a, img_b);

    // Change padding on `b` while keeping its outer size identical (100x60): `BoxGeomKey` must
    // miss the cache and emit a new `BackgroundImage` with shifted content-box origin.
    unsafe {
        NLSetPadding(b, 0, 20.0, POINT); // left
        NLSetPadding(b, 2, 20.0, POINT); // right
    }
    solve(root, 300.0, 300.0);
    let second = take_painted();
    let img_b_padded =
        prop_of(&second, 3, StyleProp::BackgroundImage).expect("re-emitted gradient");
    assert_ne!(img_b_padded, img_a);
}

#[test]
fn paint_cache_invalidates_on_dark_mode_and_color_scheme() {
    setup(
        "
        .card {
            width: 100px;
            height: 60px;
            border-radius: 12px;
            background-color: light-dark(#ffffff, #111111);
        }
        .forced-dark {
            color-scheme: dark;
        }
        ",
    );
    nuc_set_dark(false);
    let root = node(VIEW, "", 1);
    let c1 = node(VIEW, "card", 2);
    let c2 = node(VIEW, "card forced-dark", 3);
    add(root, &[c1, c2]);
    solve(root, 300.0, 300.0);
    let light = take_painted();
    assert_eq!(
        prop_of(&light, 2, StyleProp::BackgroundColor),
        Some(rgba(0xff, 0xff, 0xff))
    );
    assert_eq!(
        prop_of(&light, 3, StyleProp::BackgroundColor),
        Some(rgba(0x11, 0x11, 0x11))
    );

    nuc_set_dark(true);
    solve(root, 300.0, 300.0);
    let dark = take_painted();
    assert_eq!(
        prop_of(&dark, 2, StyleProp::BackgroundColor),
        Some(rgba(0x11, 0x11, 0x11))
    );
    nuc_set_dark(false);
}

#[test]
fn paint_direct_delivery_and_held_retry_on_node_painter() {
    use std::cell::Cell;
    thread_local! {
        static ATTACHED: Cell<bool> = const { Cell::new(false) };
        static ATTEMPTED_NODES: RefCell<Vec<*mut Node>> = const { RefCell::new(Vec::new()) };
        static NODE_PAINTED: RefCell<Vec<(*mut Node, Vec<(StyleProp, StyleValue)>)>> =
            const { RefCell::new(Vec::new()) };
    }
    unsafe extern "C" fn node_paint(n: *mut Node, bytes: *const u8, len: usize) -> bool {
        ATTEMPTED_NODES.with(|v| v.borrow_mut().push(n));
        if !ATTACHED.with(Cell::get) {
            return false;
        }
        let recs = css_paint::decode(unsafe { std::slice::from_raw_parts(bytes, len) }).unwrap();
        NODE_PAINTED.with(|p| p.borrow_mut().push((n, recs)));
        true
    }
    unsafe extern "C" fn node_resized(_n: *mut Node) {}
    unsafe extern "C" fn node_text(_n: *mut Node) {}

    ATTACHED.with(|a| a.set(false));
    ATTEMPTED_NODES.with(|v| v.borrow_mut().clear());
    NODE_PAINTED.with(|p| p.borrow_mut().clear());

    let compiled = css_compiler::compile(&[(
        "app.css",
        "
        .card { width: 100px; height: 40px; border-radius: 12px; background-color: #336699; }
        .label { color: #222222; font-size: 16px; }
        ",
    )])
    .unwrap();
    let bytes = postcard::to_allocvec(&compiled.sheet).unwrap();
    nuc_set_node_painter(Some(node_paint), Some(node_resized), Some(node_text));
    assert_eq!(
        unsafe { nuc_set_stylesheet(bytes.as_ptr(), bytes.len()) },
        0
    );

    let root = node(VIEW, "", 1);
    let card = node(VIEW, "card", 2);
    let lbl = text("label", 3);
    add(card, &[lbl]);
    add(root, &[card]);
    solve(root, 300.0, 300.0);

    // Painter returned `false`: nothing delivered yet, both `card` (direct path) and `lbl`
    // (`PendingPaint::Shared` via `queue_shared_fresh`) stay held in `paint_pending`, and
    // direct paint delivery on `card` is attempted only once in the pass.
    assert!(NODE_PAINTED.with(|p| p.borrow().is_empty()));
    assert_eq!(
        ATTEMPTED_NODES.with(|v| v.borrow().iter().filter(|&&p| p == card).count()),
        1
    );
    assert_eq!(nucss_engine::pending_paint_nodes(), 2);

    // Views attach: `nuc_deliver_held` delivers both exactly once without `NLSolve`.
    ATTACHED.with(|a| a.set(true));
    nuc_deliver_held();
    assert_eq!(nucss_engine::pending_paint_nodes(), 0);
    let delivered = NODE_PAINTED.with(|p| std::mem::take(&mut *p.borrow_mut()));
    assert_eq!(delivered.len(), 2);
    let card_recs = delivered
        .iter()
        .find(|(n, _)| *n == card)
        .map(|(_, r)| r)
        .expect("card delivered");
    assert!(card_recs
        .iter()
        .any(|(p, v)| *p == StyleProp::BorderTopLeftRadius && *v == StyleValue::Number(12.0)));
    assert!(card_recs
        .iter()
        .any(|(p, v)| *p == StyleProp::BackgroundColor && *v == rgba(0x33, 0x66, 0x99)));
    let lbl_recs = delivered
        .iter()
        .find(|(n, _)| *n == lbl)
        .map(|(_, r)| r)
        .expect("label delivered");
    assert!(lbl_recs
        .iter()
        .any(|(p, v)| *p == StyleProp::Color && *v == rgba(0x22, 0x22, 0x22)));

    // Calling `nuc_deliver_held` again delivers nothing more.
    nuc_deliver_held();
    assert!(NODE_PAINTED.with(|p| p.borrow().is_empty()));
}

#[test]
fn inline_paint_and_motion_bypass_shared_direct_path() {
    setup(
        "
        .box { width: 100px; height: 40px; border-radius: 12px; background-color: #ff0000; }
        ",
    );
    let root = node(VIEW, "", 1);
    let plain = node(VIEW, "box", 2);
    let inlined = node(VIEW, "box", 3);
    let prop = "background-color";
    unsafe { nuc_node_set_inline_paint(inlined, prop.as_ptr().cast(), prop.len()) };
    add(root, &[plain, inlined]);
    solve(root, 300.0, 300.0);
    let painted = take_painted();

    // `plain` receives both `BackgroundColor` and `BorderTopLeftRadius`.
    assert_eq!(
        prop_of(&painted, 2, StyleProp::BackgroundColor),
        Some(rgba(0xff, 0x00, 0x00))
    );
    assert_eq!(
        prop_of(&painted, 2, StyleProp::BorderTopLeftRadius),
        Some(StyleValue::Number(12.0))
    );
    // `inlined` filters out `BackgroundColor` without corrupting the shared `PaintInput` cache.
    assert_eq!(prop_of(&painted, 3, StyleProp::BackgroundColor), None);
    assert_eq!(
        prop_of(&painted, 3, StyleProp::BorderTopLeftRadius),
        Some(StyleValue::Number(12.0))
    );
}

#[test]
fn resized_not_duplicated_on_first_paint_but_fires_on_subsequent_resize_and_motion() {
    const IMAGE: u16 = 3;
    const POINT: c_int = 0;
    setup(
        "
        .card { background-color: #ffffff; border-radius: 12px; width: 100%; height: 40px; }
        .title { color: #000000; font-size: 16px; }
        .aligned { color: #000000; text-align: center; }
        .underlined { color: #000000; text-decoration-line: underline; }
        .pic { object-fit: cover; width: 100%; height: 40px; }
        .pill { border-radius: 50%; background-color: #eeeeee; width: 100%; height: 40px; }
        .hidden-box { visibility: hidden; width: 100%; height: 20px; }
        .shifted { transform: translateX(10px); width: 100%; height: 20px; }
        ",
    );

    let root = node(VIEW, "", 1);
    let card = node(VIEW, "card", 2);
    let title = text("title", 3);
    let aligned = text("aligned", 4);
    let underlined = text("underlined", 5);
    let pic = node(IMAGE, "pic", 6);
    let pill = node(VIEW, "pill", 7);
    let hid = node(VIEW, "hidden-box", 8);
    let shifted = node(VIEW, "shifted", 9);
    add(root, &[card, title, aligned, underlined, pic, pill, hid, shifted]);

    // 1st solve (mount):
    // - `card`, `pill`, `shifted` are painted for the first time inside `paint_after_layout` -> no duplicate `resized`.
    // - `title` is painted pre-layout with size-independent properties (`Color`, `FontSize`) -> no `resized`.
    // - `aligned` (`TextAlign`), `underlined` (`TextDecorationLine`), `pic` (`ObjectFit`), `hid` (`Visibility`)
    //   were painted pre-layout and are NOT size-independent -> `resized` fires!
    solve(root, 200.0, 400.0);
    let r1 = take_resized();
    assert!(!r1.contains(&2), "card must not duplicate resized on first paint");
    assert!(!r1.contains(&3), "size-independent title must not call resized");
    assert!(!r1.contains(&7), "pill must not duplicate resized on first paint");
    assert!(!r1.contains(&9), "shifted must not duplicate resized on first paint");
    assert!(r1.contains(&4), "text-align must call resized");
    assert!(r1.contains(&5), "text-decoration must call resized");
    assert!(r1.contains(&6), "object-fit must call resized");
    assert!(r1.contains(&8), "visibility must call resized");

    // 2nd solve (resize container width 200 -> 320, plus change title width explicitly):
    unsafe { NLSetWidth(title, 120.0, POINT) };
    solve(root, 320.0, 400.0);
    let r2 = take_resized();
    assert!(r2.contains(&2), "card must call resized on subsequent resize even with unchanged 12px radii");
    assert!(!r2.contains(&3), "title with only Color/FontSize must stay exempt on resize");
    assert!(r2.contains(&6), "object-fit image must call resized on resize");
    assert!(r2.contains(&7), "pill (50% radii) must call resized on resize");
    assert!(r2.contains(&8), "visibility box must call resized on resize");
    assert!(r2.contains(&9), "transformed box must call resized on resize");
}

#[test]
fn pre_match_share_distinguishes_parent_bloom_id() {
    // Neither `.foo` nor `.bar` has its own rule, so both parents share the same `Inherited::id`.
    // Only `parent_bloom_id` separates their descendants in `PreShareKey`.
    setup(".foo .child { background-color: #ff0000; }");

    // Order 1: `.bar` first (populates `pre_share`), then `.foo` (must NOT hit `.bar`'s entry).
    let root1 = node(VIEW, "", 1);
    let bar1 = node(VIEW, "bar", 2);
    let bar_c1 = node(VIEW, "child", 3);
    let bar_c2 = node(VIEW, "child", 4);
    let foo1 = node(VIEW, "foo", 5);
    let foo_c1 = node(VIEW, "child", 6);
    let foo_c2 = node(VIEW, "child", 7);
    add(bar1, &[bar_c1, bar_c2]);
    add(foo1, &[foo_c1, foo_c2]);
    add(root1, &[bar1, foo1]);
    solve(root1, 300.0, 300.0);
    let p1 = take_painted();
    assert_eq!(prop_of(&p1, 3, StyleProp::BackgroundColor), None);
    assert_eq!(prop_of(&p1, 4, StyleProp::BackgroundColor), None);
    assert_eq!(
        prop_of(&p1, 6, StyleProp::BackgroundColor),
        Some(rgba(0xff, 0x00, 0x00))
    );
    assert_eq!(
        prop_of(&p1, 7, StyleProp::BackgroundColor),
        Some(rgba(0xff, 0x00, 0x00))
    );

    // Order 2: `.foo` first, then `.bar`.
    let root2 = node(VIEW, "", 11);
    let foo2 = node(VIEW, "foo", 12);
    let foo2_c = node(VIEW, "child", 13);
    let bar2 = node(VIEW, "bar", 14);
    let bar2_c = node(VIEW, "child", 15);
    add(foo2, &[foo2_c]);
    add(bar2, &[bar2_c]);
    add(root2, &[foo2, bar2]);
    solve(root2, 300.0, 300.0);
    let p2 = take_painted();
    assert_eq!(
        prop_of(&p2, 13, StyleProp::BackgroundColor),
        Some(rgba(0xff, 0x00, 0x00))
    );
    assert_eq!(prop_of(&p2, 15, StyleProp::BackgroundColor), None);
}

#[test]
fn pre_match_share_never_skips_zero_bloom_structural_has_root_container_attrs_vars() {
    setup(
        "
        :root { --accent: #00aa00; }
        :root.alt { --accent: #0000aa; }
        .item { width: 40px; height: 20px; }
        .item:nth-child(odd) { background-color: #111111; }
        .b:last-of-type { opacity: 0.5; }
        .a + .b { background-color: #222222; }
        .host:has(.badge) { background-color: #333333; }
        .box:empty { background-color: #444444; }
        .cq-wrap { container-type: inline-size; }
        .cq-small { width: 100px; }
        .cq-large { width: 260px; }
        @container (min-width: 200px) {
            .cq-kid { background-color: #555555; }
        }
        .cq-unit { width: 50cqw; height: 10px; }
        .attr[data-state=\"open\"] { background-color: #666666; }
        .rtl-box:dir(rtl) { background-color: #777777; }
        .ctrl:disabled { background-color: #888888; }
        .var-box { background-color: var(--accent); }
        .p-own { background-color: #990000; }
        .inh-own { background-color: inherit; }
        .btn { background-color: #aaaaaa; }
        .btn:active { background-color: #bbbbbb; }
        ",
    );

    let root = node(VIEW, "", 1);

    // Structural (`:nth-child(odd)`, `:last-of-type`, `+`)
    let list = node(VIEW, "", 2);
    let i1 = node(VIEW, "item", 3);
    let i2 = node(VIEW, "item", 4);
    let a = node(VIEW, "a", 5);
    let b1 = node(VIEW, "b", 6);
    let b2 = node(VIEW, "b", 7);
    add(list, &[i1, i2, a, b1, b2]);

    // `:has(.badge)` and `:empty`
    let h_with = node(VIEW, "host", 8);
    let badge = node(VIEW, "badge", 9);
    add(h_with, &[badge]);
    let h_without = node(VIEW, "host", 10);
    let e_empty = node(VIEW, "box", 11);
    let e_full = node(VIEW, "box", 12);
    let filler = node(VIEW, "", 13);
    add(e_full, &[filler]);

    // `@container` and `cqw`
    let cq_s = node(VIEW, "cq-wrap cq-small", 14);
    let cq_sk = node(VIEW, "cq-kid cq-unit", 15);
    add(cq_s, &[cq_sk]);
    let cq_l = node(VIEW, "cq-wrap cq-large", 16);
    let cq_lk = node(VIEW, "cq-kid cq-unit", 17);
    add(cq_l, &[cq_lk]);

    // Attributes, `dir="rtl"`, flags (`disabled`)
    let attr_off = node(VIEW, "attr", 18);
    let attr_on = node(VIEW, "attr", 19);
    unsafe {
        nuc_node_set_attribute(
            attr_on,
            "data-state".as_ptr().cast(),
            "data-state".len(),
            "open".as_ptr().cast(),
            "open".len(),
        );
    }
    let dir_ltr = node(VIEW, "rtl-box", 20);
    let dir_rtl = node(VIEW, "rtl-box", 21);
    unsafe {
        nuc_node_set_attribute(
            dir_rtl,
            "dir".as_ptr().cast(),
            3,
            "rtl".as_ptr().cast(),
            3,
        );
    }
    let ctrl_en = node(VIEW, "ctrl", 22);
    let ctrl_dis = node(VIEW, "ctrl", 23);
    // CONTROL = 1, DISABLED = 2
    unsafe {
        nuc_node_set_flags(ctrl_en, 1);
        nuc_node_set_flags(ctrl_dis, 1 | 2);
    }

    // Inline vars & `inherit` from parent with own background & `:active` state
    let v_plain = node(VIEW, "var-box", 24);
    let v_inline = node(VIEW, "var-box", 25);
    unsafe {
        nuc_node_set_var(
            v_inline,
            "--accent".as_ptr().cast(),
            "--accent".len(),
            "#cc00cc".as_ptr().cast(),
            "#cc00cc".len(),
        );
    }
    let p_own = node(VIEW, "p-own", 26);
    let inh_own = node(VIEW, "inh-own", 27);
    add(p_own, &[inh_own]);
    let btn1 = node(VIEW, "btn", 28);
    let btn2 = node(VIEW, "btn", 29);
    unsafe { nuc_node_set_states(btn2, css_schema::State::PRESSED as u8) };

    add(
        root,
        &[
            list, h_with, h_without, e_empty, e_full, cq_s, cq_l, attr_off, attr_on, dir_ltr,
            dir_rtl, ctrl_en, ctrl_dis, v_plain, v_inline, p_own, btn1, btn2,
        ],
    );
    solve(root, 400.0, 400.0);
    let p = take_painted();

    assert_eq!(prop_of(&p, 3, StyleProp::BackgroundColor), Some(rgba(0x11, 0x11, 0x11)));
    assert_eq!(prop_of(&p, 4, StyleProp::BackgroundColor), None);
    assert_eq!(prop_of(&p, 6, StyleProp::BackgroundColor), Some(rgba(0x22, 0x22, 0x22)));
    assert_eq!(prop_of(&p, 7, StyleProp::BackgroundColor), None);
    assert_eq!(prop_of(&p, 7, StyleProp::Opacity), Some(StyleValue::Number(0.5)));
    assert_eq!(prop_of(&p, 8, StyleProp::BackgroundColor), Some(rgba(0x33, 0x33, 0x33)));
    assert_eq!(prop_of(&p, 10, StyleProp::BackgroundColor), None);
    assert_eq!(prop_of(&p, 11, StyleProp::BackgroundColor), Some(rgba(0x44, 0x44, 0x44)));
    assert_eq!(prop_of(&p, 12, StyleProp::BackgroundColor), None);
    assert_eq!(prop_of(&p, 15, StyleProp::BackgroundColor), None);
    assert_eq!(prop_of(&p, 17, StyleProp::BackgroundColor), Some(rgba(0x55, 0x55, 0x55)));
    assert_eq!(unsafe { NLGetFrame(cq_sk) }.width, 50.0);
    assert_eq!(unsafe { NLGetFrame(cq_lk) }.width, 130.0);
    assert_eq!(prop_of(&p, 18, StyleProp::BackgroundColor), None);
    assert_eq!(prop_of(&p, 19, StyleProp::BackgroundColor), Some(rgba(0x66, 0x66, 0x66)));
    assert_eq!(prop_of(&p, 20, StyleProp::BackgroundColor), None);
    assert_eq!(prop_of(&p, 21, StyleProp::BackgroundColor), Some(rgba(0x77, 0x77, 0x77)));
    assert_eq!(prop_of(&p, 22, StyleProp::BackgroundColor), None);
    assert_eq!(prop_of(&p, 23, StyleProp::BackgroundColor), Some(rgba(0x88, 0x88, 0x88)));
    assert_eq!(prop_of(&p, 24, StyleProp::BackgroundColor), Some(rgba(0x00, 0xaa, 0x00)));
    assert_eq!(prop_of(&p, 25, StyleProp::BackgroundColor), Some(rgba(0xcc, 0x00, 0xcc)));
    assert_eq!(prop_of(&p, 27, StyleProp::BackgroundColor), Some(rgba(0x99, 0x00, 0x00)));
    assert_eq!(prop_of(&p, 28, StyleProp::BackgroundColor), Some(rgba(0xaa, 0xaa, 0xaa)));
    assert_eq!(prop_of(&p, 29, StyleProp::BackgroundColor), Some(rgba(0xbb, 0xbb, 0xbb)));

    // `:root` class toggle updates `--accent` on `v_plain` (not `v_inline`).
    let doc = nuc_document_root();
    unsafe { nuc_node_set_class_name(doc, "alt".as_ptr().cast(), 3) };
    solve(root, 400.0, 400.0);
    let p_alt = take_painted();
    assert_eq!(prop_of(&p_alt, 24, StyleProp::BackgroundColor), Some(rgba(0x00, 0x00, 0xaa)));
    assert_eq!(prop_of(&p_alt, 25, StyleProp::BackgroundColor), None);
    // Clean up `:root` class so nothing leaks.
    unsafe { nuc_node_set_class_name(doc, "".as_ptr().cast(), 0) };
}
