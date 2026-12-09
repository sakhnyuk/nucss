//! Styled runs inside a text (nested texts), end to end through the C API: run nodes linked under a text's node as
//! NitroUI's renderer links them, styled by the cascade, and what the engine sends the text's painter (`-nuc-runs`),
//! read back with `css_paint::decode`. Also what a change restyles and re-measures, and presses.

use std::cell::{Cell, RefCell};
use std::ffi::{c_int, c_void};
use std::sync::Arc;

use css_paint::{Runs, StyleValue};
use css_schema::StyleProp;
use nucss_engine::Node;
use nucss_engine::css_ffi::*;
use nucss_engine::ffi::*;
use nucss_engine::runs_ffi::*;

const VIEW: u16 = 1;
const TEXT: u16 = 2;
const RUN: u16 = 7;

type Batch = (usize, Vec<(StyleProp, StyleValue)>);

thread_local! {
    static PAINTED: RefCell<Vec<Batch>> = const { RefCell::new(Vec::new()) };
    static MEASURED: Cell<u32> = const { Cell::new(0) };
    static TEXTS: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
    static FRAMES: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
    static PRESSED: RefCell<Vec<(u32, bool)>> = const { RefCell::new(Vec::new()) };
}

unsafe extern "C" fn paint(owner: *mut c_void, bytes: *const u8, len: usize) {
    let records = css_paint::decode(unsafe { std::slice::from_raw_parts(bytes, len) }).unwrap();
    PAINTED.with(|p| p.borrow_mut().push((owner as usize, records)));
}
unsafe extern "C" fn resized(_: *mut c_void) {}
unsafe extern "C" fn text_changed(owner: *mut c_void) {
    TEXTS.with(|t| t.borrow_mut().push(owner as usize));
}
unsafe extern "C" fn on_frame(owner: *mut c_void, _: f32, _: f32, _: f32, _: f32) {
    FRAMES.with(|f| f.borrow_mut().push(owner as usize));
}
unsafe extern "C" fn measure(_: *mut c_void, _: f32, _: c_int, _: f32, _: c_int) -> NLSize {
    MEASURED.with(|m| m.set(m.get() + 1));
    NLSize { width: 120.0, height: 20.0 }
}
unsafe extern "C" fn pressed(id: u32, gone: bool) {
    PRESSED.with(|p| p.borrow_mut().push((id, gone)));
}

fn setup(css: &str) {
    nuc_set_painter(Some(paint), Some(resized), Some(text_changed));
    let compiled = css_compiler::compile(&[("app.css", css)]).unwrap_or_else(|e| panic!("{e:?}"));
    let bytes = postcard::to_allocvec(&compiled.sheet).unwrap();
    assert_eq!(unsafe { nuc_set_stylesheet(bytes.as_ptr(), bytes.len()) }, 0);
    take();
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

/// A text: a measured leaf with an owner.
fn text(class: &str, owner: usize) -> *mut Node {
    let n = node(TEXT, class, owner);
    unsafe { NLSetMeasureCallback(n, owner as *mut c_void, Some(measure)) };
    n
}

/// A run: a nested text's node, as the package's run class makes it (a layout node with no measure function; its
/// owner would be the run's placeholder view).
fn run(class: &str, owner: usize) -> *mut Node {
    node(RUN, class, owner)
}

fn add(parent: *mut Node, children: &[*mut Node]) {
    for c in children {
        unsafe { NLAppendChild(parent, *c) };
    }
}

fn pieces(text: *mut Node, list: &[(u32, u32, *mut Node)]) {
    let list: Vec<NUCPiece> = list.iter().map(|(start, end, run)| NUCPiece { start: *start, end: *end, run: *run }).collect();
    unsafe { nuc_text_set_pieces(text, list.as_ptr(), list.len()) };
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

fn of(painted: &[Batch], owner: usize) -> Vec<(StyleProp, StyleValue)> {
    painted.iter().filter(|(o, _)| *o == owner).flat_map(|(_, r)| r.iter().cloned()).collect()
}

/// The runs value an owner was sent last, if it was sent one.
fn runs(painted: &[Batch], owner: usize) -> Option<Arc<Runs>> {
    of(painted, owner).into_iter().rev().find_map(|(p, v)| match (p, v) {
        (StyleProp::Runs, StyleValue::Runs(r)) => Some(r),
        _ => None,
    })
}

/// A value's spans as `(start, end, styles)`.
fn spans(r: &Runs) -> Vec<(u32, u32, Vec<(StyleProp, StyleValue)>)> {
    r.spans.iter().map(|s| (s.start, s.end, s.styles.clone())).collect()
}

fn rgb(r: u8, g: u8, b: u8) -> StyleValue {
    StyleValue::Rgba { r, g, b, a: 255 }
}

fn get(styles: &[(StyleProp, StyleValue)], p: StyleProp) -> Option<StyleValue> {
    styles.iter().find(|(q, _)| *q == p).map(|(_, v)| v.clone())
}

const P: usize = 10;

/// `I accept the terms of service.`: a text with a bold run and a link.
///     0            13    18  21        30
///     "I accept the " [b: "terms"] " of " [link: "service"] "."
fn paragraph(text_class: &str, bold_class: &str, link_class: &str) -> (*mut Node, *mut Node, *mut Node, *mut Node) {
    let root = NLCreate(1.0);
    let p = text(text_class, P);
    let b = run(bold_class, 11);
    let link = run(link_class, 12);
    add(root, &[p]);
    add(p, &[b, link]);
    pieces(p, &[(13, 18, b), (22, 29, link)]);
    (root, p, b, link)
}

#[test]
fn a_run_is_styled_by_the_cascade_and_sent_as_a_range_of_its_text() {
    setup(
        ".p { color: #333333; font-size: 14px }
         .p Text { font-weight: 700 }
         .link { color: #0000ff; text-decoration-line: underline }",
    );
    let (root, _, _, _) = paragraph("p", "", "link");
    solve(root);
    let painted = take();
    // The text's own styles, as before.
    let own = of(&painted, P);
    assert_eq!(get(&own, StyleProp::Color), Some(rgb(0x33, 0x33, 0x33)));
    assert_eq!(get(&own, StyleProp::FontSize), Some(StyleValue::Number(14.0)));
    assert_eq!(get(&own, StyleProp::FontWeight), None, "`.p Text` is the runs', not the text's");
    // Its runs: only what differs from the text. A run inherits the text's color and size.
    let r = runs(&painted, P).expect("the text gets its runs");
    let s = spans(&r);
    assert_eq!(s.len(), 2);
    assert_eq!((s[0].0, s[0].1), (13, 18));
    assert_eq!(s[0].2, vec![(StyleProp::FontWeight, StyleValue::Number(700.0))]);
    assert_eq!((s[1].0, s[1].1), (22, 29));
    assert_eq!(get(&s[1].2, StyleProp::Color), Some(rgb(0, 0, 255)));
    assert_eq!(get(&s[1].2, StyleProp::FontWeight), Some(StyleValue::Number(700.0)));
    assert!(get(&s[1].2, StyleProp::TextDecorationLine).is_some());
    assert_eq!(get(&s[1].2, StyleProp::FontSize), None, "inherited unchanged: not sent");
    assert_eq!(r.flags, 0);
    assert!(r.dropped.is_empty());
    // A run is no view: nothing is painted for it, it gets no frame.
    assert!(of(&painted, 11).is_empty() && of(&painted, 12).is_empty());
    let frames = FRAMES.with(|f| f.borrow().clone());
    assert!(frames.contains(&P) && !frames.contains(&11) && !frames.contains(&12), "{frames:?}");
}

#[test]
fn a_text_with_runs_is_a_leaf_measured_once() {
    setup(".p { color: #333333 } .b { font-weight: 700 }");
    let (root, p, _, _) = paragraph("p", "b", "b");
    // What a text without runs costs here (this test's texts tell no min-content: two questions, docs/internals/TAFFY-PERF.md).
    let plain_root = NLCreate(1.0);
    let plain_text = text("p", 99);
    add(plain_root, &[plain_text]);
    MEASURED.with(|m| m.set(0));
    solve(plain_root);
    let plain = MEASURED.with(Cell::get);
    MEASURED.with(|m| m.set(0));
    solve(root);
    assert_eq!(MEASURED.with(Cell::get), plain, "measured as a text without runs");
    let (f, g) = unsafe { (NLGetFrame(p), NLGetFrame(plain_text)) };
    assert_eq!((f.width, f.height), (g.width, g.height), "the frame of a text without runs, not a block of its runs");
    assert_eq!(f.height, 20.0);
    // Nothing changed: nothing styled, measured or painted again.
    take();
    solve(root);
    assert_eq!(MEASURED.with(Cell::get), plain);
    assert!(take().is_empty());
}

#[test]
fn selectors_see_runs_as_elements() {
    setup(
        ".p > Text:first-child { color: #ff0000 }
         .p > Text:nth-child(2) { color: #00ff00 }
         .p:has(.mark) { letter-spacing: 1px }
         Text[data-kind=\"em\"] { font-style: italic }
         .a + .mark { font-weight: 600 }",
    );
    let root = NLCreate(1.0);
    let p = text("p", P);
    let a = run("a", 11);
    let b = run("mark", 12);
    add(root, &[p]);
    add(p, &[a, b]);
    unsafe { nuc_node_set_attribute(b, c"data-kind".as_ptr(), 9, c"em".as_ptr(), 2) };
    pieces(p, &[(0, 3, a), (4, 8, b)]);
    solve(root);
    let painted = take();
    assert_eq!(get(&of(&painted, P), StyleProp::LetterSpacing), Some(StyleValue::Number(1.0)), ":has() on the text reads a run");
    let s = spans(&runs(&painted, P).unwrap());
    assert_eq!(get(&s[0].2, StyleProp::Color), Some(rgb(255, 0, 0)));
    assert_eq!(get(&s[1].2, StyleProp::Color), Some(rgb(0, 255, 0)));
    assert!(get(&s[1].2, StyleProp::FontStyle).is_some());
    assert_eq!(get(&s[1].2, StyleProp::FontWeight), Some(StyleValue::Number(600.0)));
}

#[test]
fn a_run_inherits_custom_properties_and_its_em_is_its_parents_font_size() {
    setup(
        ".card { --accent: #ff8800 }
         .p { font-size: 10px }
         .big { font-size: 2em; color: var(--accent) }
         .bigger { font-size: 1.5em }",
    );
    let root = NLCreate(1.0);
    let card = node(VIEW, "card", 1);
    let p = text("p", P);
    let big = run("big", 11);
    let bigger = run("bigger", 12);
    add(root, &[card]);
    add(card, &[p]);
    add(p, &[big]);
    add(big, &[bigger]);
    pieces(p, &[(0, 2, big), (2, 5, bigger), (5, 6, big)]);
    solve(root);
    let s = spans(&runs(&take(), P).unwrap());
    assert_eq!(s.len(), 3);
    assert_eq!(get(&s[0].2, StyleProp::FontSize), Some(StyleValue::Number(20.0)));
    assert_eq!(get(&s[0].2, StyleProp::Color), Some(rgb(0xff, 0x88, 0)));
    // The inner run: its own size from the outer run's, the outer run's color inherited.
    assert_eq!(get(&s[1].2, StyleProp::FontSize), Some(StyleValue::Number(30.0)));
    assert_eq!(get(&s[1].2, StyleProp::Color), Some(rgb(0xff, 0x88, 0)));
    assert_eq!(s[2].2, s[0].2);
}

#[test]
fn an_inner_run_overrides_one_property_and_inherits_the_rest_and_a_runs_custom_property_reaches_it() {
    setup(
        ".p { color: #111111; font-size: 12px; letter-spacing: 1px }
         .outer { --tone: #00aa00; color: #0000ff; font-weight: 700; font-style: italic; font-size: 1.5em }
         .inner { color: var(--tone); font-size: 2em }
         .reset { font-style: normal }",
    );
    let root = NLCreate(1.0);
    let p = text("p", P);
    let outer = run("outer", 11);
    let inner = run("inner", 12);
    let reset = run("reset", 13);
    add(root, &[p]);
    add(p, &[outer]);
    add(outer, &[inner, reset]);
    pieces(p, &[(0, 4, outer), (4, 8, inner), (8, 12, reset)]);
    solve(root);
    let s = spans(&runs(&take(), P).unwrap());
    assert_eq!(s.len(), 3);
    // The outer run: its own declarations; the text's letter spacing is inherited unchanged, so it isn't sent.
    assert_eq!(get(&s[0].2, StyleProp::Color), Some(rgb(0, 0, 255)));
    assert_eq!(get(&s[0].2, StyleProp::FontSize), Some(StyleValue::Number(18.0)));
    assert_eq!(get(&s[0].2, StyleProp::FontWeight), Some(StyleValue::Number(700.0)));
    assert!(get(&s[0].2, StyleProp::FontStyle).is_some());
    assert_eq!(get(&s[0].2, StyleProp::LetterSpacing), None);
    // The inner run: the color from the custom property the outer run sets, its `em` of the outer run's size, and
    // the weight and style it doesn't declare, inherited from the outer run.
    assert_eq!(get(&s[1].2, StyleProp::Color), Some(rgb(0, 0xaa, 0)));
    assert_eq!(get(&s[1].2, StyleProp::FontSize), Some(StyleValue::Number(36.0)));
    assert_eq!(get(&s[1].2, StyleProp::FontWeight), Some(StyleValue::Number(700.0)));
    assert_eq!(get(&s[1].2, StyleProp::FontStyle), get(&s[0].2, StyleProp::FontStyle));
    // A run that puts one inherited property back: only that one differs from the outer run.
    assert_eq!(get(&s[2].2, StyleProp::FontStyle), None, "normal again: as the text itself");
    assert_eq!(get(&s[2].2, StyleProp::Color), Some(rgb(0, 0, 255)));
    assert_eq!(get(&s[2].2, StyleProp::FontSize), Some(StyleValue::Number(18.0)));
    assert_eq!(get(&s[2].2, StyleProp::FontWeight), Some(StyleValue::Number(700.0)));
}

#[test]
fn an_outer_runs_decoration_and_background_stay_on_an_inner_run() {
    setup(
        ".link { color: #0000ff; text-decoration-line: underline; background-color: #ffff00 }
         .b { font-weight: 700; color: #ff0000; text-decoration-line: none }",
    );
    let root = NLCreate(1.0);
    let p = text("", P);
    let link = run("link", 11);
    let b = run("b", 12);
    add(root, &[p]);
    add(p, &[link]);
    add(link, &[b]);
    pieces(p, &[(0, 4, link), (4, 8, b)]);
    solve(root);
    let s = spans(&runs(&take(), P).unwrap());
    assert_eq!(s.len(), 2);
    let line = get(&s[0].2, StyleProp::TextDecorationLine).unwrap();
    // A decoration propagates: the inner run can't remove it, and it keeps the color of the box that declares it.
    assert_eq!(get(&s[1].2, StyleProp::TextDecorationLine), Some(line));
    assert_eq!(get(&s[1].2, StyleProp::TextDecorationColor), Some(rgb(0, 0, 255)));
    assert_eq!(get(&s[1].2, StyleProp::Color), Some(rgb(255, 0, 0)));
    assert_eq!(get(&s[1].2, StyleProp::BackgroundColor), Some(rgb(255, 255, 0)));
    assert_eq!(get(&s[0].2, StyleProp::TextDecorationColor), Some(rgb(0, 0, 255)), "the link's own line, in its color");
}

#[test]
fn a_texts_own_underline_keeps_its_color_under_a_colored_run() {
    setup(".p { color: #111111; text-decoration-line: underline } .r { color: #ff0000 } .same { font-weight: 700 }");
    let (root, _, _, _) = paragraph("p", "r", "same");
    solve(root);
    let painted = take();
    // The text's line goes out with its color, so it stays that color under every run: a run adds nothing for it.
    assert_eq!(get(&of(&painted, P), StyleProp::TextDecorationColor), Some(rgb(0x11, 0x11, 0x11)));
    let s = spans(&runs(&painted, P).unwrap());
    assert_eq!(s[0].2, vec![(StyleProp::Color, rgb(255, 0, 0))]);
    assert_eq!(s[1].2, vec![(StyleProp::FontWeight, StyleValue::Number(700.0))]);
}

#[test]
fn a_runs_class_change_restyles_the_run_and_sends_the_text_one_value() {
    setup(".p { color: #333333 } .on { color: #ff0000 } .heavy { font-weight: 700 }");
    let (root, _, b, _) = paragraph("p", "", "");
    solve(root);
    assert!(runs(&take(), P).is_none(), "runs that change nothing send nothing");
    // A color: a new value, no new measurement.
    MEASURED.with(|m| m.set(0));
    unsafe { nuc_node_set_class_name(b, c"on".as_ptr(), 2) };
    solve(root);
    let painted = take();
    assert_eq!(painted.len(), 1, "one batch, the text's: {painted:?}");
    assert_eq!(of(&painted, P).len(), 1, "only its runs");
    assert_eq!(spans(&runs(&painted, P).unwrap()), vec![(13, 18, vec![(StyleProp::Color, rgb(255, 0, 0))])]);
    assert_eq!(MEASURED.with(Cell::get), 0, "a color doesn't size the text");
    // A weight: the text is measured again.
    unsafe { nuc_node_set_class_name(b, c"on heavy".as_ptr(), 8) };
    solve(root);
    assert!(MEASURED.with(Cell::get) > 0);
    assert_eq!(runs(&take(), P).unwrap().spans[0].styles.len(), 2);
    // Back to nothing: the text is told it has no styled piece.
    unsafe { nuc_node_set_class_name(b, c"".as_ptr(), 0) };
    solve(root);
    assert!(runs(&take(), P).unwrap().spans.is_empty());
}

#[test]
fn pieces_that_move_resize_the_text_only_when_their_styles_size_it() {
    setup(".c { color: #ff0000 } .w { font-weight: 700 }");
    let (root, p, b, link) = paragraph("", "c", "w");
    solve(root);
    take();
    MEASURED.with(|m| m.set(0));
    // The colored piece moves: the same string, another range. Nothing to measure.
    pieces(p, &[(0, 5, b), (22, 29, link)]);
    solve(root);
    assert_eq!(spans(&runs(&take(), P).unwrap())[0].0, 0);
    assert_eq!(MEASURED.with(Cell::get), 0);
    // The bold piece moves: other words are bold now.
    pieces(p, &[(0, 5, b), (6, 12, link)]);
    solve(root);
    assert!(MEASURED.with(Cell::get) > 0);
    assert_eq!(spans(&runs(&take(), P).unwrap())[1].0, 6);
}

#[test]
fn a_run_added_or_removed_changes_what_selectors_match_and_the_value() {
    setup(".p > Text:last-child { color: #ff0000 } .p:has(.x) { letter-spacing: 2px }");
    let root = NLCreate(1.0);
    let p = text("p", P);
    let a = run("", 11);
    add(root, &[p]);
    add(p, &[a]);
    pieces(p, &[(0, 3, a)]);
    solve(root);
    assert_eq!(spans(&runs(&take(), P).unwrap()), vec![(0, 3, vec![(StyleProp::Color, rgb(255, 0, 0))])]);
    // A second run: the first is no longer the last child.
    let b = run("x", 12);
    add(p, &[b]);
    pieces(p, &[(0, 3, a), (4, 6, b)]);
    solve(root);
    let painted = take();
    assert_eq!(get(&of(&painted, P), StyleProp::LetterSpacing), Some(StyleValue::Number(2.0)));
    assert_eq!(spans(&runs(&painted, P).unwrap()), vec![(4, 6, vec![(StyleProp::Color, rgb(255, 0, 0))])]);
    // It goes: as before. A piece that still names it is ignored (its node is not the text's any more).
    unsafe {
        NLRemoveChild(p, b);
        NLDestroy(b);
    }
    solve(root);
    let painted = take();
    assert_eq!(get(&of(&painted, P), StyleProp::LetterSpacing), Some(StyleValue::Null));
    assert_eq!(spans(&runs(&painted, P).unwrap()), vec![(0, 3, vec![(StyleProp::Color, rgb(255, 0, 0))])]);
}

#[test]
fn a_runs_inline_style_beats_its_rules_and_loses_to_important() {
    setup(".r { color: #00ff00; font-size: 12px } .strict { font-weight: 300 !important }");
    let (root, _, b, link) = paragraph("", "r", "r strict");
    unsafe {
        nuc_run_set_inline(b, 2 | 4, 0xff0000ff, 20.0, 0);
        nuc_run_set_inline(link, 8, 0, 0.0, 700);
    }
    solve(root);
    let s = spans(&runs(&take(), P).unwrap());
    assert_eq!(get(&s[0].2, StyleProp::Color), Some(rgb(255, 0, 0)));
    assert_eq!(get(&s[0].2, StyleProp::FontSize), Some(StyleValue::Number(20.0)));
    assert_eq!(get(&s[1].2, StyleProp::Color), Some(rgb(0, 255, 0)));
    assert_eq!(get(&s[1].2, StyleProp::FontWeight), Some(StyleValue::Number(300.0)));
    // Removed: the rule's values again.
    unsafe { nuc_run_set_inline(b, 0, 0, 0.0, 0) };
    solve(root);
    let s = spans(&runs(&take(), P).unwrap());
    assert_eq!(get(&s[0].2, StyleProp::Color), Some(rgb(0, 255, 0)));
    assert_eq!(get(&s[0].2, StyleProp::FontSize), Some(StyleValue::Number(12.0)));
}

#[test]
fn what_a_run_declares_and_cannot_take_is_named_for_the_report() {
    setup(".r { color: #ff0000; padding: 4px; text-align: center; border-radius: 50% }");
    let (root, _, _, _) = paragraph("", "r", "");
    solve(root);
    let r = runs(&take(), P).unwrap();
    assert_eq!(spans(&r), vec![(13, 18, vec![(StyleProp::Color, rgb(255, 0, 0))])], "a box's styles are not a run's");
    for p in [StyleProp::PaddingTop, StyleProp::PaddingLeft, StyleProp::TextAlign, StyleProp::BorderTopLeftRadius] {
        assert!(r.dropped.contains(&p), "{p:?} in {:?}", r.dropped);
    }
    assert!(!r.dropped.contains(&StyleProp::Color));
}

#[test]
fn a_text_with_runs_and_no_style_of_its_own_gets_them_back_when_its_view_rebuilds_its_text() {
    setup(".r { color: #ff0000 }");
    let (root, p, _, _) = paragraph("", "r", "");
    solve(root);
    assert!(of(&take(), P).iter().all(|(prop, _)| *prop == StyleProp::Runs));
    TEXTS.with(|t| t.borrow_mut().clear());
    // NitroUI's label (and the package's) marks its node dirty after building its text from its props.
    unsafe { NLMarkDirty(p) };
    solve(root);
    assert_eq!(TEXTS.with(|t| t.borrow().clone()), vec![P]);
}

#[test]
fn a_press_is_for_the_innermost_element_that_takes_one() {
    setup(".link:active { color: #ff0000 } .b { font-weight: 700 }");
    nuc_set_press_listener(Some(pressed));
    let root = NLCreate(1.0);
    let p = text("", P);
    let link = run("link", 11);
    let b = run("b", 12);
    let plain = run("b", 13);
    add(root, &[p]);
    add(p, &[link, plain]);
    add(link, &[b]);
    //  0      6 [link 6..11 [b 11..15]] 15..16 [plain 16..20]
    pieces(p, &[(6, 11, link), (11, 15, b), (16, 20, plain)]);
    unsafe { nuc_node_set_press(link, 7) };
    solve(root);
    let r = runs(&take(), P).unwrap();
    assert_eq!(r.flags, Runs::TOUCHES);
    let fired = || PRESSED.with(|f| std::mem::take(&mut *f.borrow_mut()));
    // On the bold word inside the link: the link is pressed, and `:active` shows while the touch is down.
    assert!(unsafe { nuc_text_touch(p, 12, 0) });
    let s = spans(&runs(&take(), P).expect("`:active` restyles the link at once"));
    assert_eq!(get(&s[0].2, StyleProp::Color), Some(rgb(255, 0, 0)));
    assert_eq!(get(&s[1].2, StyleProp::Color), Some(rgb(255, 0, 0)), "the bold word inherits it");
    assert!(unsafe { nuc_text_touch(p, 8, 1) }, "still on the link");
    assert!(unsafe { nuc_text_touch(p, 8, 2) });
    assert_eq!(fired(), vec![(7, false)]);
    assert_eq!(get(&spans(&runs(&take(), P).unwrap())[0].2, StyleProp::Color), None, "released");
    // Off the link before the finger lifts: no press.
    assert!(unsafe { nuc_text_touch(p, 7, 0) });
    assert!(!unsafe { nuc_text_touch(p, 2, 1) });
    assert!(!unsafe { nuc_text_touch(p, 2, 2) });
    assert!(fired().is_empty());
    // On a run that takes no press, on plain text, on no character: nothing, with no text handler.
    for offset in [17, 2, -1] {
        assert!(!unsafe { nuc_text_touch(p, offset, 0) });
        assert!(!unsafe { nuc_text_touch(p, offset, 2) });
    }
    assert!(fired().is_empty());
    // The text itself can be pressed: everything that is not the link is the text's.
    unsafe { nuc_node_set_press(p, 3) };
    for offset in [17, 2, -1] {
        assert!(unsafe { nuc_text_touch(p, offset, 0) });
        assert!(unsafe { nuc_text_touch(p, offset, 2) });
    }
    assert_eq!(fired(), vec![(3, false), (3, false), (3, false)]);
    assert!(unsafe { nuc_text_touch(p, 9, 0) } && unsafe { nuc_text_touch(p, 9, 2) });
    assert_eq!(fired(), vec![(7, false)], "the link's, not the text's");
    // A cancelled touch presses nothing.
    assert!(unsafe { nuc_text_touch(p, 9, 0) });
    assert!(!unsafe { nuc_text_touch(p, 9, 3) });
    assert!(!unsafe { nuc_text_touch(p, 9, 2) });
    assert!(fired().is_empty());
}

#[test]
fn destroyed_elements_leave_nothing_behind_and_their_press_ids_are_told() {
    setup(".r { color: #ff0000; padding: 2px }");
    nuc_set_press_listener(Some(pressed));
    let (root, p, b, link) = paragraph("", "r", "r");
    unsafe {
        nuc_node_set_press(b, 21);
        nuc_node_set_press(p, 20);
        nuc_run_set_inline(link, 8, 0, 0.0, 700);
    }
    solve(root);
    assert_eq!(run_registry_sizes(), [1, 1, 2, 2], "a text; an inline style; two runs' dropped lists; two press ids");
    // A press in progress on a run that goes away ends.
    assert!(unsafe { nuc_text_touch(p, 14, 0) });
    unsafe {
        NLRemoveChild(p, b);
        NLDestroy(b);
    }
    assert!(!unsafe { nuc_text_touch(p, 14, 2) });
    // The listener hears of the dead id at the next call from the package, never from the destruction.
    assert_eq!(PRESSED.with(|f| std::mem::take(&mut *f.borrow_mut())), vec![(21, true)]);
    unsafe {
        NLDestroy(link);
        NLDestroy(p);
        NLDestroy(root);
    }
    assert_eq!(run_registry_sizes(), [0, 0, 0, 0]);
    let other = NLCreate(1.0);
    unsafe { nuc_node_set_press(other, 0) };
    assert_eq!(PRESSED.with(|f| std::mem::take(&mut *f.borrow_mut())), vec![(20, true)]);
    unsafe { NLDestroy(other) };
}

#[test]
fn replacing_press_listener_drops_stale_ids_from_previous_bundle() {
    setup(".r { color: #ff0000 }");
    nuc_set_press_listener(Some(pressed));
    let (root1, p1, b1, link1) = paragraph("", "r", "r");
    unsafe {
        nuc_node_set_press(b1, 1);
        nuc_node_set_press(p1, 2);
        // Destroy b1 before the next bundle loads so its id (1) is queued in `dead`.
        NLRemoveChild(p1, b1);
        NLDestroy(b1);
    }
    // A new JS bundle replaces the listener and reuses ids starting from 1.
    nuc_set_press_listener(Some(pressed));
    let (root2, p2, b2, link2) = paragraph("", "r", "r");
    unsafe {
        nuc_node_set_press(b2, 1);
        // Late GC of p1 (previous bundle's id 2) must not queue a dead notification either.
        NLDestroy(link1);
        NLDestroy(p1);
        NLDestroy(root1);
    }
    solve(root2);
    assert!(unsafe { nuc_text_touch(p2, 14, 0) });
    assert!(unsafe { nuc_text_touch(p2, 14, 2) });
    assert_eq!(
        PRESSED.with(|f| std::mem::take(&mut *f.borrow_mut())),
        vec![(1, false)],
        "stale dead ids from the previous listener must not leak into the new one",
    );
    unsafe {
        NLDestroy(b2);
        NLDestroy(link2);
        NLDestroy(p2);
        NLDestroy(root2);
    }
}

#[test]
fn a_run_under_a_view_styles_nothing_and_breaks_no_layout() {
    setup(".box { padding: 5px }");
    let root = NLCreate(1.0);
    let b = node(VIEW, "box", 1);
    let child = node(VIEW, "", 2);
    let stray = run("", 3);
    add(root, &[b]);
    add(b, &[child, stray]);
    unsafe { NLSetHeight(child, 30.0, 0) };
    solve(root);
    let f = unsafe { NLGetFrame(child) };
    assert_eq!((f.x, f.y, f.height), (5.0, 5.0, 30.0), "the view's children are laid out as before");
}

// ---------------------------------------------------------------------------------------------
// The oracle: after any sequence of changes, a text's runs value equals that of the same tree built afresh.

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
    fn pick<'a>(&mut self, of: &[&'a str]) -> &'a str {
        of[self.below(of.len())]
    }
}

/// A run of the model: its classes, whether it is pressed, its parent run (an index before it; `None`: the text).
#[derive(Clone)]
struct RunModel {
    class: String,
    pressed: bool,
    parent: Option<usize>,
}

const ORACLE_CLASSES: &[&str] = &["a", "b", "c", "a b", "b c", ""];
const ORACLE_SELECTORS: &[&str] = &[
    ".a", ".b", ".c", "Text.b", ".p > .a", ".p > Text", ".a .b", ".a > .c", ".a + .b", ".b ~ .c", ".p:has(.b)",
    ".a:has(.c)", ".p > Text:first-child", "Text:last-child", "Text:nth-child(2)", ".a:active", ".a:active .b",
    ".p:has(.c:active) > .a", ".b:not(.c)", ".p > .a:only-child",
];
const ORACLE_DECLARATIONS: &[&str] = &[
    "color: #ff0000", "color: #00ff00", "color: #0000ff", "font-weight: 700", "font-weight: 300", "font-style: italic",
    "letter-spacing: 2px", "text-decoration-line: underline", "text-decoration-line: none", "background-color: #ffff00",
    "font-size: 1.5em", "opacity: 0.5", "--x: #123456", "color: var(--x)",
];

/// The current values of an owner: its batches folded in order (a `Null` removes).
fn folded(painted: &[Batch], owner: usize, into: &mut Vec<(StyleProp, StyleValue)>) {
    for (p, v) in of(painted, owner) {
        into.retain(|(q, _)| *q != p);
        if v != StyleValue::Null {
            into.push((p, v));
        }
    }
    into.sort_by_key(|(p, _)| p.code());
}

/// What an owner shows: its own styles and its runs' spans (no value and a value with no span are the same).
fn shown(values: &[(StyleProp, StyleValue)]) -> (Vec<(StyleProp, StyleValue)>, Vec<(u32, u32, Vec<(StyleProp, StyleValue)>)>) {
    let own: Vec<_> = values.iter().filter(|(p, _)| *p != StyleProp::Runs).cloned().collect();
    let runs = values
        .iter()
        .find_map(|(p, v)| match (p, v) {
            (StyleProp::Runs, StyleValue::Runs(r)) => Some(spans(r)),
            _ => None,
        })
        .unwrap_or_default();
    (own, runs)
}

/// Builds a model's tree under a new root: the text (owner `owner`), its runs, a piece of five characters for each.
fn build(model: &[RunModel], owner: usize) -> (*mut Node, *mut Node, Vec<*mut Node>) {
    let root = NLCreate(1.0);
    let p = text("p", owner);
    add(root, &[p]);
    let mut nodes: Vec<*mut Node> = Vec::new();
    for (i, m) in model.iter().enumerate() {
        let n = run(&m.class, owner + 1 + i);
        add(m.parent.map_or(p, |at| nodes[at]), &[n]);
        if m.pressed {
            unsafe { nuc_node_set_states(n, 1) };
        }
        nodes.push(n);
    }
    set_pieces(p, &nodes);
    (root, p, nodes)
}

fn set_pieces(p: *mut Node, nodes: &[*mut Node]) {
    let list: Vec<(u32, u32, *mut Node)> = nodes.iter().enumerate().map(|(i, n)| (i as u32 * 10, i as u32 * 10 + 5, *n)).collect();
    pieces(p, &list);
}

fn destroy(root: *mut Node, p: *mut Node, nodes: Vec<*mut Node>) {
    unsafe {
        for n in nodes.into_iter().rev() {
            NLDestroy(n);
        }
        NLDestroy(p);
        NLDestroy(root);
    }
}

fn oracle_case(seed: u64) -> Result<(), String> {
    let mut r = Rng(seed | 1);
    let mut css = String::new();
    for _ in 0..(3 + r.below(6)) {
        css += &format!("{} {{ {} }}\n", r.pick(ORACLE_SELECTORS), r.pick(ORACLE_DECLARATIONS));
    }
    setup(&css);
    let mut model: Vec<RunModel> = Vec::new();
    for i in 0..(1 + r.below(5)) {
        let parent = if i > 0 && r.below(3) == 0 { Some(r.below(i)) } else { None };
        model.push(RunModel { class: r.pick(ORACLE_CLASSES).to_owned(), pressed: false, parent });
    }
    let (root, p, mut nodes) = build(&model, 1000);
    solve(root);
    let mut current = Vec::new();
    folded(&take(), 1000, &mut current);
    let mut log = vec![format!("css:\n{css}model: {:?}", model.iter().map(|m| (&m.class, m.parent)).collect::<Vec<_>>())];
    for step in 0..12 {
        let what = match r.below(4) {
            _ if model.is_empty() => 2,
            n => n,
        };
        match what {
            0 => {
                let at = r.below(model.len());
                let class = r.pick(ORACLE_CLASSES);
                model[at].class = class.to_owned();
                unsafe { nuc_node_set_class_name(nodes[at], class.as_ptr().cast(), class.len()) };
                log.push(format!("{step}: class of {at} = {class:?}"));
            }
            1 => {
                let at = r.below(model.len());
                model[at].pressed = !model[at].pressed;
                unsafe { nuc_node_set_states(nodes[at], u8::from(model[at].pressed)) };
                log.push(format!("{step}: pressed of {at} = {}", model[at].pressed));
            }
            2 => {
                let parent = if !model.is_empty() && r.below(2) == 0 { Some(r.below(model.len())) } else { None };
                let class = r.pick(ORACLE_CLASSES);
                model.push(RunModel { class: class.to_owned(), pressed: false, parent });
                let n = run(class, 2000 + step);
                add(parent.map_or(p, |at| nodes[at]), &[n]);
                nodes.push(n);
                set_pieces(p, &nodes);
                log.push(format!("{step}: a run {class:?} under {parent:?}"));
            }
            _ => {
                // The last run goes (it has no children: children come after their parents).
                let at = model.len() - 1;
                let parent = model[at].parent.map_or(p, |i| nodes[i]);
                unsafe {
                    NLRemoveChild(parent, nodes[at]);
                    NLDestroy(nodes[at]);
                }
                model.pop();
                nodes.pop();
                set_pieces(p, &nodes);
                log.push(format!("{step}: run {at} removed"));
            }
        }
        solve(root);
        folded(&take(), 1000, &mut current);
        // The same tree built afresh.
        let (fresh_root, fresh_p, fresh_nodes) = build(&model, 5000);
        solve(fresh_root);
        let mut fresh = Vec::new();
        folded(&take(), 5000, &mut fresh);
        destroy(fresh_root, fresh_p, fresh_nodes);
        take();
        if shown(&current) != shown(&fresh) {
            return Err(format!("seed {seed}\n{}\nincremental: {:?}\nfresh:       {:?}", log.join("\n"), shown(&current), shown(&fresh)));
        }
    }
    destroy(root, p, nodes);
    Ok(())
}

#[test]
fn the_incremental_runs_value_equals_a_fresh_one() {
    // One thread, one engine: every case loads its own stylesheet.
    let failures: Vec<String> = (1..=400u64).filter_map(|seed| oracle_case(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15)).err()).collect();
    assert!(failures.is_empty(), "{} of 400 cases differ; the first:\n{}", failures.len(), failures[0]);
}
