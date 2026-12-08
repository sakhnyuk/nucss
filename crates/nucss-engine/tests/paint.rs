//! Painting end to end: CSS loaded through the C API, nodes laid out, and what the engine sends a
//! native painter, read back with `css_paint::decode`.

use std::cell::RefCell;
use std::ffi::{c_int, c_void};

use css_paint::StyleValue;
use css_schema::StyleProp;
use nucss_engine::Node;
use nucss_engine::css_ffi::*;
use nucss_engine::ffi::*;

const VIEW: u16 = 1;
const TEXT: u16 = 2;
const POINT: c_int = 0;

/// A batch the painter received: its owner and its records.
type Batch = (usize, Vec<(StyleProp, StyleValue)>);

thread_local! {
    /// What the painter received, and the owners told of a new size.
    static PAINTED: RefCell<Vec<Batch>> = const { RefCell::new(Vec::new()) };
    static RESIZED: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
    static MEASURED: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    static TEXTS: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
}

unsafe extern "C" fn paint(owner: *mut c_void, bytes: *const u8, len: usize) {
    let records = css_paint::decode(unsafe { std::slice::from_raw_parts(bytes, len) }).unwrap();
    PAINTED.with(|p| p.borrow_mut().push((owner as usize, records)));
}

unsafe extern "C" fn resized(owner: *mut c_void) {
    RESIZED.with(|r| r.borrow_mut().push(owner as usize));
}

unsafe extern "C" fn text_changed(owner: *mut c_void) {
    TEXTS.with(|t| t.borrow_mut().push(owner as usize));
}

unsafe extern "C" fn on_frame(_: *mut c_void, _: f32, _: f32, _: f32, _: f32) {}

unsafe extern "C" fn measure(_: *mut c_void, _: f32, _: c_int, _: f32, _: c_int) -> NLSize {
    MEASURED.with(|m| m.set(m.get() + 1));
    NLSize {
        width: 40.0,
        height: 16.0,
    }
}

fn setup(css: &str) {
    nuc_set_painter(Some(paint), Some(resized), Some(text_changed));
    let compiled = css_compiler::compile(&[("app.css", css)]).unwrap_or_else(|e| panic!("{e:?}"));
    let bytes = postcard::to_allocvec(&compiled.sheet).unwrap();
    assert_eq!(
        unsafe { nuc_set_stylesheet(bytes.as_ptr(), bytes.len()) },
        0
    );
    take();
}

/// A node with an owner (its id is the owner's address the painter sees).
fn node(element: u16, class: &str, owner: usize) -> *mut Node {
    let n = NLCreate(1.0);
    unsafe {
        nuc_node_set_element(n, element);
        nuc_node_set_class_name(n, class.as_ptr().cast(), class.len());
        NLSetFrameCallback(n, owner as *mut c_void, Some(on_frame));
    }
    n
}

fn text(class: &str, owner: usize) -> *mut Node {
    let n = node(TEXT, class, owner);
    unsafe { NLSetMeasureCallback(n, owner as *mut c_void, Some(measure)) };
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

/// What was painted since the last call, by owner.
fn take() -> Vec<Batch> {
    RESIZED.with(|r| r.borrow_mut().clear());
    PAINTED.with(|p| std::mem::take(&mut *p.borrow_mut()))
}

fn rgba(r: u8, g: u8, b: u8) -> StyleValue {
    StyleValue::Rgba { r, g, b, a: 255 }
}

fn of(painted: &[Batch], owner: usize) -> Vec<(StyleProp, StyleValue)> {
    painted
        .iter()
        .filter(|(o, _)| *o == owner)
        .flat_map(|(_, r)| r.iter().cloned())
        .collect()
}

#[test]
fn a_background_and_inherited_text_color_reach_the_painter() {
    setup(".card { background-color: #ff0000; color: #00ff00; padding: 4px; }");
    let root = NLCreate(1.0);
    let card = node(VIEW, "card", 1);
    let label = text("", 2);
    add(root, &[card]);
    add(card, &[label]);
    solve(root, 200.0, 200.0);
    let painted = take();
    assert_eq!(
        of(&painted, 1),
        vec![(StyleProp::BackgroundColor, rgba(255, 0, 0))]
    );
    assert_eq!(of(&painted, 2), vec![(StyleProp::Color, rgba(0, 255, 0))]);
}

#[test]
fn nothing_declared_nothing_painted() {
    setup(".card { padding: 4px; }");
    let root = NLCreate(1.0);
    let card = node(VIEW, "card", 1);
    let label = text("", 2);
    add(root, &[card]);
    add(card, &[label]);
    solve(root, 200.0, 200.0);
    assert!(take().is_empty());
}

#[test]
fn a_class_change_sends_only_the_difference_and_a_reset() {
    setup(".a { background-color: #ff0000; opacity: 0.5; } .b { opacity: 0.5; }");
    let root = NLCreate(1.0);
    let v = node(VIEW, "a", 1);
    add(root, &[v]);
    solve(root, 100.0, 100.0);
    take();
    unsafe { nuc_node_set_class_name(v, "b".as_ptr().cast(), 1) };
    solve(root, 100.0, 100.0);
    assert_eq!(
        of(&take(), 1),
        vec![(StyleProp::BackgroundColor, StyleValue::Null)]
    );
    // Unchanged: nothing goes out.
    solve(root, 100.0, 100.0);
    assert!(take().is_empty());
}

#[test]
fn the_inline_style_keeps_its_properties() {
    setup(".a { background-color: #ff0000; opacity: 0.5; }");
    let root = NLCreate(1.0);
    let v = node(VIEW, "a", 1);
    let names = "background-color";
    unsafe { nuc_node_set_inline_paint(v, names.as_ptr().cast(), names.len()) };
    add(root, &[v]);
    solve(root, 100.0, 100.0);
    assert_eq!(
        of(&take(), 1),
        vec![(StyleProp::Opacity, StyleValue::Number(0.5))]
    );
}

#[test]
fn percent_radii_wait_for_the_box_and_follow_it() {
    setup(".pill { border-radius: 50%; height: 20px; }");
    let root = NLCreate(1.0);
    let v = node(VIEW, "pill", 1);
    unsafe { NLSetWidth(v, 60.0, POINT) };
    add(root, &[v]);
    solve(root, 100.0, 100.0);
    let first = of(&take(), 1);
    assert!(
        first
            .iter()
            .any(|(p, v)| *p == StyleProp::BorderTopLeftRadius
                && matches!(v, StyleValue::Pair(30.0, 10.0))),
        "{first:?}"
    );
    unsafe { NLSetWidth(v, 40.0, POINT) };
    solve(root, 100.0, 100.0);
    let second = of(&take(), 1);
    assert!(
        second
            .iter()
            .any(|(p, v)| *p == StyleProp::BorderTopLeftRadius
                && matches!(v, StyleValue::Pair(20.0, 10.0))),
        "{second:?}"
    );
}

#[test]
fn a_font_size_change_remeasures_the_text() {
    setup(".s { font-size: 12px; } .l { font-size: 20px; }");
    let root = NLCreate(1.0);
    let t = text("s", 1);
    add(root, &[t]);
    solve(root, 100.0, 100.0);
    assert!(
        of(&take(), 1)
            .iter()
            .any(|(p, _)| *p == StyleProp::FontSize)
    );
    // Unchanged: no new measurement.
    MEASURED.with(|m| m.set(0));
    solve(root, 100.0, 100.0);
    assert_eq!(MEASURED.with(|m| m.get()), 0);
    unsafe { nuc_node_set_class_name(t, "l".as_ptr().cast(), 1) };
    solve(root, 100.0, 100.0);
    assert!(
        MEASURED.with(|m| m.get()) > 0,
        "the new font measures again"
    );
    assert!(
        of(&take(), 1)
            .iter()
            .any(|(p, v)| *p == StyleProp::FontSize && *v == StyleValue::Number(20.0))
    );
}

#[test]
fn a_gradient_whose_stops_come_from_custom_properties() {
    // Tailwind's `bg-linear-to-br from-violet-500 to-fuchsia-500`: the gradient's whole argument
    // list is one `var()` whose value has commas, and its positions are registered properties.
    setup(
        "@property --pos { syntax: '<length-percentage>'; inherits: false; initial-value: 0%; }\n\
         .g { --dir: to bottom right; --from: red; --to: blue;\n\
              --stops: var(--via, var(--dir), var(--from) var(--pos), var(--to) 100%);\n\
              background-image: linear-gradient(var(--stops)); }",
    );
    let root = NLCreate(1.0);
    let v = node(VIEW, "g", 1);
    unsafe { NLSetHeight(v, 10.0, POINT) };
    add(root, &[v]);
    solve(root, 100.0, 100.0);
    let painted = of(&take(), 1);
    assert!(
        painted
            .iter()
            .any(|(p, _)| *p == StyleProp::BackgroundImage),
        "{painted:?}"
    );
}

#[test]
fn an_image_of_ours_clips_its_picture_with_a_class_or_without() {
    // HTML's UA stylesheet: `img { overflow: clip }`. nucss's `Image` is a CSS box with a
    // class or without.
    setup(".avatar { width: 40px; height: 40px; border-radius: 50%; }");
    let root = NLCreate(1.0);
    let styled = node(4, "avatar", 1);
    let plain = node(4, "", 2);
    add(root, &[styled, plain]);
    solve(root, 100.0, 100.0);
    let painted = take();
    for id in [1, 2] {
        let list = of(&painted, id);
        assert!(
            list.iter()
                .any(|(p, v)| *p == StyleProp::OverflowX && *v != StyleValue::Null),
            "{list:?}"
        );
    }
}

#[test]
fn a_painted_text_its_view_rebuilt_gets_its_styles_back_before_measuring() {
    // NitroUI's label builds its text from its props and marks its node dirty: the painter is
    // asked to lay the CSS text styles over it again at the next solve. A text CSS doesn't paint
    // isn't.
    setup(".t { color: #ff0000; }");
    let root = NLCreate(1.0);
    let styled = text("t", 1);
    let plain = text("", 2);
    add(root, &[styled, plain]);
    solve(root, 100.0, 100.0);
    take();
    TEXTS.with(|t| t.borrow_mut().clear());
    unsafe {
        NLMarkDirty(styled);
        NLMarkDirty(plain);
    }
    solve(root, 100.0, 100.0);
    assert_eq!(TEXTS.with(|t| t.borrow().clone()), vec![1]);
}

#[test]
fn fonts_registered_late_restyle_and_measure_the_painted_texts() {
    // A face of `@font-face` registered after texts were styled (a hot update): the host says so, and
    // every painted text of a laid-out tree gets its text styles again and is measured again. A text
    // CSS doesn't paint keeps the platform's font; with no painted text laid out, nothing happens.
    setup(".t { font-family: \"Brand\"; }");
    nuc_fonts_changed();
    assert_eq!(MEASURED.with(std::cell::Cell::get), 0);
    let root = NLCreate(1.0);
    let box_ = node(VIEW, "", 3);
    let styled = text("t", 1);
    let plain = text("", 2);
    add(root, &[box_, plain]);
    add(box_, &[styled]);
    solve(root, 100.0, 100.0);
    take();
    TEXTS.with(|t| t.borrow_mut().clear());
    let before = MEASURED.with(std::cell::Cell::get);
    // An unrelated solve measures nothing again.
    solve(root, 100.0, 100.0);
    assert_eq!(MEASURED.with(std::cell::Cell::get), before);
    assert!(TEXTS.with(|t| t.borrow().is_empty()));
    nuc_fonts_changed();
    assert_eq!(TEXTS.with(|t| t.borrow().clone()), vec![1], "the styles go back over the painted text");
    assert!(MEASURED.with(std::cell::Cell::get) > before, "the text is measured with its new font");
    assert!(!unsafe { NLIsDirty(styled) }, "the roots were laid out");
    // A second word with nothing new measures again all the same: the engine doesn't know the fonts.
    let again = MEASURED.with(std::cell::Cell::get);
    nuc_fonts_changed();
    assert!(MEASURED.with(std::cell::Cell::get) > again);
}

// The painter addressed by node (`nuc_set_node_painter`), as on Android, where NitroUI's frame owner
// is its own C++ object and the painter finds the view from the node.

thread_local! {
    /// What the node painter received, by node address; nodes it can't find a view for yet.
    static BY_NODE: RefCell<Vec<(usize, Vec<(StyleProp, StyleValue)>)>> = const { RefCell::new(Vec::new()) };
    static NODE_RESIZED: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
    static NODE_TEXTS: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
    static VIEWLESS: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
}

unsafe extern "C" fn paint_node(n: *mut Node, bytes: *const u8, len: usize) -> bool {
    if VIEWLESS.with(|v| v.borrow().contains(&(n as usize))) {
        return false;
    }
    let records = css_paint::decode(unsafe { std::slice::from_raw_parts(bytes, len) }).unwrap();
    BY_NODE.with(|p| p.borrow_mut().push((n as usize, records)));
    true
}

unsafe extern "C" fn resized_node(n: *mut Node) {
    NODE_RESIZED.with(|r| r.borrow_mut().push(n as usize));
}

unsafe extern "C" fn text_changed_node(n: *mut Node) {
    NODE_TEXTS.with(|t| t.borrow_mut().push(n as usize));
}

fn setup_by_node(css: &str) {
    setup(css);
    nuc_set_node_painter(Some(paint_node), Some(resized_node), Some(text_changed_node));
}

fn by_node(n: *mut Node) -> Vec<(StyleProp, StyleValue)> {
    BY_NODE.with(|p| {
        p.borrow()
            .iter()
            .filter(|(m, _)| *m == n as usize)
            .flat_map(|(_, r)| r.iter().cloned())
            .collect()
    })
}

#[test]
fn a_node_painter_gets_the_node_and_the_owner_painter_nothing() {
    setup_by_node(".card { background-color: #ff0000; color: #00ff00; }");
    let root = NLCreate(1.0);
    let card = node(VIEW, "card", 1);
    let label = text("", 2);
    add(root, &[card]);
    add(card, &[label]);
    solve(root, 200.0, 200.0);
    assert!(take().is_empty(), "the owner painter was replaced");
    assert_eq!(
        by_node(card),
        vec![(StyleProp::BackgroundColor, rgba(255, 0, 0))]
    );
    assert_eq!(by_node(label), vec![(StyleProp::Color, rgba(0, 255, 0))]);
}

#[test]
fn a_node_whose_view_isnt_found_keeps_its_paint_for_the_next_solve() {
    setup_by_node(".a { background-color: #ff0000; } .b { background-color: #0000ff; }");
    let root = NLCreate(1.0);
    let v = node(VIEW, "a", 1);
    add(root, &[v]);
    VIEWLESS.with(|m| m.borrow_mut().push(v as usize));
    solve(root, 200.0, 200.0);
    assert!(by_node(v).is_empty());
    // The view turns up; nothing else changed: the next solve delivers what waited.
    VIEWLESS.with(|m| m.borrow_mut().clear());
    solve(root, 200.0, 200.0);
    assert_eq!(by_node(v), vec![(StyleProp::BackgroundColor, rgba(255, 0, 0))]);
    // Delivered once: a later solve sends nothing again.
    BY_NODE.with(|p| p.borrow_mut().clear());
    solve(root, 200.0, 200.0);
    assert!(by_node(v).is_empty());
    // A change made while the view is missing merges with nothing lost and nothing stale.
    VIEWLESS.with(|m| m.borrow_mut().push(v as usize));
    unsafe { nuc_node_set_class_name(v, "b".as_ptr().cast(), 1) };
    solve(root, 200.0, 200.0);
    VIEWLESS.with(|m| m.borrow_mut().clear());
    solve(root, 200.0, 200.0);
    assert_eq!(by_node(v), vec![(StyleProp::BackgroundColor, rgba(0, 0, 255))]);
}

#[test]
fn a_held_paint_goes_out_when_the_host_asks_with_no_solve() {
    setup_by_node(".a { background-color: #ff0000; }");
    let root = NLCreate(1.0);
    let v = node(VIEW, "a", 1);
    add(root, &[v]);
    VIEWLESS.with(|m| m.borrow_mut().push(v as usize));
    solve(root, 200.0, 200.0);
    assert!(by_node(v).is_empty());
    // Still no view: asking delivers nothing and the paint stays held.
    nuc_deliver_held();
    assert!(by_node(v).is_empty());
    // The view comes into a window (a list's cell laid out ahead of a scroll): the host asks, nothing is solved.
    VIEWLESS.with(|m| m.borrow_mut().clear());
    nuc_deliver_held();
    assert_eq!(by_node(v), vec![(StyleProp::BackgroundColor, rgba(255, 0, 0))]);
    assert!(!unsafe { NLIsDirty(root) }, "nothing was laid out");
    // Delivered once: asking again, or the next solve, sends nothing.
    BY_NODE.with(|p| p.borrow_mut().clear());
    nuc_deliver_held();
    solve(root, 200.0, 200.0);
    assert!(by_node(v).is_empty());
}

#[test]
fn a_node_painter_hears_of_new_sizes_and_rebuilt_texts_by_node() {
    setup_by_node(".pill { border-radius: 50%; height: 20px; } .t { color: #ff0000; }");
    let root = NLCreate(1.0);
    let v = node(VIEW, "pill", 1);
    let t = text("t", 2);
    unsafe { NLSetWidth(v, 60.0, POINT) };
    add(root, &[v, t]);
    solve(root, 100.0, 100.0);
    NODE_RESIZED.with(|r| r.borrow_mut().clear());
    unsafe { NLSetWidth(v, 40.0, POINT) };
    solve(root, 100.0, 100.0);
    assert!(NODE_RESIZED.with(|r| r.borrow().contains(&(v as usize))));
    NODE_TEXTS.with(|t| t.borrow_mut().clear());
    unsafe { NLMarkDirty(t) };
    solve(root, 100.0, 100.0);
    assert_eq!(NODE_TEXTS.with(|x| x.borrow().clone()), vec![t as usize]);
}

/// `font-weight: bolder` reaches the painter as the weight it computes to against the parent's,
/// and follows a new weight of the parent.
#[test]
fn a_relative_weight_reaches_the_painter_as_a_number() {
    setup(
        ".card { font-weight: 300; } .card.strong { font-weight: 600; } .t { font-weight: bolder; }",
    );
    let root = NLCreate(1.0);
    let card = node(VIEW, "card", 1);
    let label = text("t", 2);
    add(root, &[card]);
    add(card, &[label]);
    solve(root, 200.0, 200.0);
    assert_eq!(
        of(&take(), 2),
        [(StyleProp::FontWeight, StyleValue::Number(400.0))]
    );
    let cls = "card strong";
    unsafe { nuc_node_set_class_name(card, cls.as_ptr().cast(), cls.len()) };
    solve(root, 200.0, 200.0);
    assert_eq!(
        of(&take(), 2),
        [(StyleProp::FontWeight, StyleValue::Number(900.0))]
    );
}

#[test]
fn tailwinds_line_height_through_var_and_calc_reaches_the_painter_as_em() {
    // Tailwind 4: `line-height: var(--tw-leading, var(--text-sm--line-height))` with
    // `--text-sm--line-height: calc(1.25 / 0.875)` and the size in rem. A unitless number, as
    // `line-height: 1.2` is: an em multiple the painter applies to the size it draws (checked on
    // Android after a report that it wasn't applied there: the emulator's font scale was 0.94).
    setup(
        ".page { --text-sm: 0.875rem; --text-sm--line-height: calc(1.25 / 0.875); } \
         .text-sm { font-size: var(--text-sm); line-height: var(--tw-leading, var(--text-sm--line-height)); } \
         .plain { font-size: 14px; line-height: 1.2; }",
    );
    let root = NLCreate(1.0);
    let page = node(VIEW, "page", 9);
    let tw = text("text-sm", 1);
    let plain = text("plain", 2);
    add(root, &[page]);
    add(page, &[tw, plain]);
    solve(root, 200.0, 200.0);
    let p = take();
    let get = |o: usize, prop: StyleProp| of(&p, o).into_iter().find(|(k, _)| *k == prop).map(|(_, v)| v);
    assert_eq!(get(1, StyleProp::FontSize), Some(StyleValue::Number(14.0)));
    match get(1, StyleProp::LineHeight) {
        Some(StyleValue::Em(k)) => assert!((k - 1.25 / 0.875).abs() < 1e-5, "{k}"),
        other => panic!("{other:?}"),
    }
    assert_eq!(get(2, StyleProp::LineHeight), Some(StyleValue::Em(1.2)));
}

#[test]
fn system_colors_reach_the_painter_as_roles() {
    use css_schema::ColorRole;
    setup(
        ":root { --ink: CanvasText; } \
         .card { background-color: Canvas; color: var(--ink); border: 1px solid ButtonBorder; } \
         .mark { background-color: Mark; color: MarkText; }",
    );
    let root = NLCreate(1.0);
    let card = node(VIEW, "card", 1);
    let label = text("", 2);
    let mark = text("mark", 3);
    add(root, &[card]);
    add(card, &[label, mark]);
    solve(root, 200.0, 200.0);
    let painted = take();
    let card_paint = of(&painted, 1);
    assert!(card_paint.contains(&(StyleProp::BackgroundColor, StyleValue::ColorRole(ColorRole::Background))));
    assert!(card_paint.contains(&(StyleProp::BorderTopColor, StyleValue::ColorRole(ColorRole::SystemGray))));
    // Inherited through a custom property, still the role: the host resolves it for the text's own view.
    assert_eq!(of(&painted, 2), vec![(StyleProp::Color, StyleValue::ColorRole(ColorRole::Label))]);
    let mark_paint = of(&painted, 3);
    assert!(mark_paint.contains(&(StyleProp::BackgroundColor, StyleValue::ColorRole(ColorRole::SystemYellow))));
    assert!(mark_paint.contains(&(StyleProp::Color, rgba(0, 0, 0))));
}

/// The background of `owner` in what was painted.
fn background(painted: &[Batch], owner: usize) -> Option<StyleValue> {
    of(painted, owner)
        .into_iter()
        .rev()
        .find(|(p, _)| *p == StyleProp::BackgroundColor)
        .map(|(_, v)| v)
}

/// `light-dark()` takes the branch of the element's used color scheme (CSS Color 5), not the
/// app's: a `color-scheme: dark` box in a light app is dark, and so is what it holds, a
/// `color-scheme: light` box inside it is light again, an unregistered custom property's
/// `light-dark()` is picked where it is used. `prefers-color-scheme` stays the app's.
#[test]
fn light_dark_follows_the_elements_color_scheme() {
    setup(
        ".ld { color-scheme: dark; background-color: light-dark(#ffffff, #000000); --ink: light-dark(#ff0000, #0000ff); } \
         .c { background-color: light-dark(#ffffff, #000000); } \
         .v { background-color: var(--ink); } \
         .l { color-scheme: light; background-color: light-dark(#ffffff, #000000); } \
         .lv { color-scheme: light; background-color: var(--ink); } \
         .m { background-color: #00ff00; } @media (prefers-color-scheme: dark) { .m { background-color: #ff00ff; } } \
         .both { color-scheme: light dark; background-color: light-dark(#ffffff, #000000); }",
    );
    nuc_set_dark(false);
    let root = NLCreate(1.0);
    let ld = node(VIEW, "ld", 1);
    let (c, v, l, lv, m) = (node(VIEW, "c", 2), node(VIEW, "v", 3), node(VIEW, "l", 4), node(VIEW, "lv", 5), node(VIEW, "m", 6));
    let both = node(VIEW, "both", 7);
    add(root, &[ld]);
    add(ld, &[c, v, l, lv, m, both]);
    solve(root, 200.0, 200.0);
    let painted = take();
    let (white, black) = (rgba(255, 255, 255), rgba(0, 0, 0));
    assert_eq!(background(&painted, 1), Some(black.clone()), "{painted:?}");
    assert_eq!(background(&painted, 2), Some(black.clone()));
    assert_eq!(background(&painted, 3), Some(rgba(0, 0, 255)));
    assert_eq!(background(&painted, 4), Some(white.clone()));
    assert_eq!(background(&painted, 5), Some(rgba(255, 0, 0)));
    assert_eq!(background(&painted, 6), Some(rgba(0, 255, 0)));
    // `light dark`: the preference, light here.
    assert_eq!(background(&painted, 7), Some(white.clone()));
    // The app goes dark: forced schemes keep their colors; the media query and `light dark` follow.
    nuc_set_dark(true);
    let painted = take();
    assert_eq!(background(&painted, 1), None, "{painted:?}");
    assert_eq!(background(&painted, 4), None);
    assert_eq!(background(&painted, 6), Some(rgba(255, 0, 255)));
    assert_eq!(background(&painted, 7), Some(black));
    nuc_set_dark(false);
}

const TEXT_INPUT: u16 = 5;

/// A text field takes the border, radius and shadow its author gives it, as a browser's
/// devolvable field does (CSS UI 4 §7.2.1) and React Native's `TextInput` does; one with only
/// text styles and a background keeps the platform's look (nothing else is sent).
#[test]
fn a_text_field_takes_the_authors_box() {
    setup(
        ".in { height: 44px; border-radius: 6px; border: 2px solid #ff0000; background-color: #fef08a; \
         box-shadow: 0 1px 2px #000000; } .plain { background-color: #fef08a; color: #00ff00; }",
    );
    let root = NLCreate(1.0);
    let field = node(TEXT_INPUT, "in", 1);
    let plain = node(TEXT_INPUT, "plain", 2);
    add(root, &[field, plain]);
    solve(root, 300.0, 300.0);
    let painted = take();
    let props: Vec<StyleProp> = of(&painted, 1).into_iter().map(|(p, _)| p).collect();
    for p in [
        StyleProp::BorderTopWidth,
        StyleProp::BorderLeftColor,
        StyleProp::BorderTopLeftRadius,
        StyleProp::BoxShadow,
        StyleProp::BackgroundColor,
    ] {
        assert!(props.contains(&p), "{p:?} not sent: {painted:?}");
    }
    let plain: Vec<StyleProp> = of(&painted, 2).into_iter().map(|(p, _)| p).collect();
    assert_eq!(plain, [StyleProp::Color, StyleProp::BackgroundColor], "{painted:?}");
}

/// A text field's `::placeholder` reaches its painter as one record of the part's own styles
/// (style 194), computed against the field's values (a custom property of the field, `em` of
/// its font size); only what the part's rules declare, nothing for a field without them.
#[test]
fn a_placeholder_is_a_record_of_the_parts_styles() {
    setup(
        ".in { color: #ff0000; font-size: 10px; --ph: #00ff00; } \
         .in::placeholder { color: var(--ph); font-size: 2em; opacity: 0.5; } \
         .in.blue::placeholder { color: #0000ff !important; } \
         .in.blue::placeholder { color: #ffffff; }",
    );
    let root = NLCreate(1.0);
    let (a, b, c) = (node(TEXT_INPUT, "in", 1), node(TEXT_INPUT, "in blue", 2), node(TEXT_INPUT, "other", 3));
    add(root, &[a, b, c]);
    solve(root, 300.0, 300.0);
    let painted = take();
    let part = |owner: usize| {
        of(&painted, owner).into_iter().find(|(p, _)| *p == StyleProp::Placeholder).map(|(_, v)| v)
    };
    let records = |list: &[(StyleProp, StyleValue)]| Some(StyleValue::Records(list.to_vec().into()));
    assert_eq!(
        part(1),
        records(&[
            (StyleProp::Color, rgba(0, 255, 0)),
            (StyleProp::Opacity, StyleValue::Number(0.5)),
            (StyleProp::FontSize, StyleValue::Number(20.0)),
        ]),
        "{painted:?}"
    );
    assert_eq!(
        part(2),
        records(&[
            (StyleProp::Color, rgba(0, 0, 255)),
            (StyleProp::Opacity, StyleValue::Number(0.5)),
            (StyleProp::FontSize, StyleValue::Number(20.0)),
        ])
    );
    assert_eq!(part(3), None);
    // The field's own color is its, not its placeholder's.
    assert!(of(&painted, 1).contains(&(StyleProp::Color, rgba(255, 0, 0))));
}

/// A platform role is the platform's declaration at the root, as a user agent's stylesheet would
/// make it (docs/JS-VALUES.md): an author's declaration of the same name wins where it reaches, by
/// the cascade and inheritance, and the role stays elsewhere. shadcn's tokens are named so
/// (`--background`, `--accent`).
#[test]
fn an_author_s_declaration_of_a_role_s_name_replaces_the_role_where_it_reaches() {
    setup(".card { --accent: #ff0000; } .box { background-color: var(--accent); }");
    let root = NLCreate(1.0);
    let card = node(VIEW, "card", 1);
    let inside = node(VIEW, "box", 2);
    let outside = node(VIEW, "box", 3);
    add(root, &[card, outside]);
    add(card, &[inside]);
    solve(root, 200.0, 200.0);
    let painted = take();
    assert_eq!(of(&painted, 2), vec![(StyleProp::BackgroundColor, rgba(255, 0, 0))]);
    assert_eq!(
        of(&painted, 3),
        vec![(StyleProp::BackgroundColor, StyleValue::ColorRole(css_schema::ColorRole::Accent))]
    );
}

#[test]
fn a_role_s_name_declared_at_the_root_is_the_author_s_everywhere() {
    setup(":root { --background: #112233; } .box { background-color: var(--background); color: var(--label); }");
    let root = NLCreate(1.0);
    let a = node(VIEW, "box", 1);
    let b = node(VIEW, "", 2);
    let c = node(VIEW, "box", 3);
    add(root, &[a, b]);
    add(b, &[c]);
    solve(root, 200.0, 200.0);
    let painted = take();
    for owner in [1, 3] {
        let got = of(&painted, owner);
        assert!(got.contains(&(StyleProp::BackgroundColor, rgba(0x11, 0x22, 0x33))), "{owner}: {got:?}");
    }
}

#[test]
fn a_background_tile_fills_the_frame_the_view_was_given() {
    // Three boxes in thirds of 320px at one pixel a point: laid out 106.67 wide each, given frames
    // snapped to whole pixels (107, 106, 107). A tile of the layout's size would leave the last
    // pixel of a 107 frame to the next tile.
    setup(
        ".row { display: flex; flex-direction: row; width: 336px; gap: 8px; }\n\
         .cell { flex: 1; height: 50px; background-image: repeating-linear-gradient(90deg, red 0 8px, blue 8px 16px); }",
    );
    let root = NLCreate(1.0);
    let row = node(VIEW, "row", 9);
    let cells = [node(VIEW, "cell", 1), node(VIEW, "cell", 2), node(VIEW, "cell", 3)];
    add(row, &cells);
    add(root, &[row]);
    solve(root, 400.0, 100.0);
    let painted = take();
    let widths: Vec<f32> = (1..=3)
        .map(|owner| {
            let image = of(&painted, owner)
                .into_iter()
                .rev()
                .find(|(p, _)| *p == StyleProp::BackgroundImage);
            match image {
                Some((_, StyleValue::Layers(layers))) => layers[0].tile[2],
                other => panic!("{other:?}"),
            }
        })
        .collect();
    assert_eq!(widths, [107.0, 106.0, 107.0]);
}

#[test]
fn font_size_reading_registered_em_matches_computed_em() {
    setup(
        "@property --reg { syntax: '<length>'; inherits: true; initial-value: 0px; }\n\
         .parent { font-size: 10px; }\n\
         .txt { --reg: 2em; font-size: var(--reg); }",
    );
    let root = NLCreate(1.0);
    let parent = node(VIEW, "parent", 1);
    let txt = node(TEXT, "txt", 2);
    add(parent, &[txt]);
    add(root, &[parent]);
    solve(root, 200.0, 100.0);
    let painted = take();
    let fs = of(&painted, 2)
        .into_iter()
        .rev()
        .find(|(p, _)| *p == StyleProp::FontSize);
    assert_eq!(fs, Some((StyleProp::FontSize, StyleValue::Number(20.0))));
}
