//! The stylesheet replaced while the app runs: what a `.css` edit under the dev server does (docs/CSS-LOADING.md).
//! `nuc_set_stylesheet` on a tree that is already styled must behave as a browser does when a stylesheet is
//! edited: every node is styled against the new sheet, a value that changes and has a transition plays it, an
//! animation the edit doesn't touch keeps running, a state held by the user stays.

use std::cell::{Cell, RefCell};
use std::ffi::{c_char, c_void};

use css_motion::wire::Record;
use css_paint::StyleValue;
use css_schema::StyleProp;
use nucss_engine::Node;
use nucss_engine::css_ffi::*;
use nucss_engine::ffi::*;
use nucss_engine::motion_ffi::*;

const VIEW: u16 = 1;

#[derive(Clone, Debug, PartialEq)]
enum Got {
    Motion(usize, Vec<Record>),
    Paint(usize, Vec<(StyleProp, StyleValue)>),
}

thread_local! {
    static GOT: RefCell<Vec<Got>> = const { RefCell::new(Vec::new()) };
    static NOW: Cell<f64> = const { Cell::new(100.0) };
    static FRAMES: RefCell<Vec<(usize, f32, f32)>> = const { RefCell::new(Vec::new()) };
}

unsafe extern "C" fn paint(owner: *mut c_void, bytes: *const u8, len: usize) {
    let records = css_paint::decode(unsafe { std::slice::from_raw_parts(bytes, len) }).unwrap();
    GOT.with(|g| g.borrow_mut().push(Got::Paint(owner as usize, records)));
}

unsafe extern "C" fn resized(_: *mut c_void) {}

unsafe extern "C" fn text_changed(_: *mut c_void) {}

unsafe extern "C" fn on_frame(owner: *mut c_void, _: f32, _: f32, w: f32, h: f32) {
    FRAMES.with(|f| f.borrow_mut().push((owner as usize, w, h)));
}

unsafe extern "C" fn now() -> f64 {
    NOW.with(Cell::get)
}

unsafe extern "C" fn motion(owner: *mut c_void, bytes: *const u8, len: usize) {
    let records =
        css_motion::wire::decode(unsafe { std::slice::from_raw_parts(bytes, len) }).unwrap();
    GOT.with(|g| g.borrow_mut().push(Got::Motion(owner as usize, records)));
}

unsafe extern "C" fn schedule(_: u8, _: f64) {}

unsafe extern "C" fn event(_: *mut Node, _: u8, _: *const c_char, _: usize, _: f64) {}

/// Compiles and loads a stylesheet, as the app does at start and at every `.css` edit.
fn load(css: &str) {
    let compiled = css_compiler::compile(&[("app.css", css)]).unwrap_or_else(|e| panic!("{e:?}"));
    let bytes = postcard::to_allocvec(&compiled.sheet).unwrap();
    assert_eq!(
        unsafe { nuc_set_stylesheet(bytes.as_ptr(), bytes.len()) },
        0
    );
}

fn setup(css: &str) {
    nuc_set_animator(Some(now), Some(motion), Some(schedule), Some(event));
    nuc_set_painter(Some(paint), Some(resized), Some(text_changed));
    load(css);
    take();
}

fn take() -> Vec<Got> {
    GOT.with(|g| std::mem::take(&mut *g.borrow_mut()))
}

/// A root with one view of `class` (owner 1), laid out once.
fn one(class: &str) -> (*mut Node, *mut Node) {
    let root = NLCreate(1.0);
    let a = NLCreate(1.0);
    unsafe {
        nuc_node_set_element(a, VIEW);
        nuc_node_set_class_name(a, class.as_ptr().cast(), class.len());
        NLSetFrameCallback(a, 1 as *mut c_void, Some(on_frame));
        NLAppendChild(root, a);
        NLSolve(root, 300.0, 600.0);
        NLApplyLayout(root);
    }
    (root, a)
}

fn painted(got: &[Got]) -> Vec<(StyleProp, StyleValue)> {
    got.iter()
        .filter_map(|g| match g {
            Got::Paint(1, records) => Some(records.clone()),
            _ => None,
        })
        .flatten()
        .collect()
}

fn records(got: &[Got]) -> Vec<Record> {
    got.iter()
        .filter_map(|g| match g {
            Got::Motion(1, records) => Some(records.clone()),
            _ => None,
        })
        .flatten()
        .collect()
}

fn size() -> (f32, f32) {
    FRAMES.with(|f| {
        f.borrow()
            .last()
            .map_or((f32::NAN, f32::NAN), |(_, w, h)| (*w, *h))
    })
}

#[test]
fn a_replaced_stylesheet_styles_and_lays_out_the_tree_again_by_itself() {
    setup(".a { width: 40px; height: 20px; opacity: 1; }");
    let _tree = one("a");
    assert_eq!(size(), (40.0, 20.0));
    take();
    // No class changes and the host asks for no layout: the engine does both.
    load(".a { width: 70px; height: 20px; opacity: 0.5; }");
    assert_eq!(size(), (70.0, 20.0));
    assert_eq!(
        painted(&take()),
        [(StyleProp::Opacity, StyleValue::Number(0.5))]
    );
    // The same stylesheet again changes nothing on screen.
    load(".a { width: 70px; height: 20px; opacity: 0.5; }");
    assert!(take().is_empty());
}

#[test]
fn a_value_the_new_stylesheet_changes_plays_its_transition() {
    setup(".a { opacity: 1; transition: opacity 200ms linear; }");
    let _tree = one("a");
    take();
    load(".a { opacity: 0.25; transition: opacity 200ms linear; }");
    let got = take();
    let sent = records(&got);
    assert!(
        matches!(sent.as_slice(), [Record::Transition(t)] if t.style == StyleProp::Opacity && t.duration == 200.0),
        "{got:?}"
    );
    assert_eq!(
        painted(&got),
        [(StyleProp::Opacity, StyleValue::Number(0.25))]
    );
}

const PULSE: &str = "@keyframes pulse { from { opacity: 1 } to { opacity: 0.2 } } \
                     .a { animation: pulse 2s linear infinite alternate; }";

#[test]
fn an_animation_the_edit_doesnt_touch_keeps_running() {
    setup(PULSE);
    let _tree = one("a");
    let started = records(&take());
    assert!(
        matches!(started.as_slice(), [Record::Animations(list)] if list.len() == 1),
        "{started:?}"
    );
    NOW.with(|n| n.set(100.7));
    // Another rule changes; the animation's own rules are the same text.
    load(&format!("{PULSE} .b {{ color: #ff0000; }}"));
    let got = take();
    assert!(
        records(&got).is_empty(),
        "the animator is told nothing: the run goes on from where it is: {got:?}"
    );
}

#[test]
fn an_animation_whose_key_frames_the_edit_changes_goes_on_with_the_new_ones() {
    setup(PULSE);
    let _tree = one("a");
    let Some(Record::Animations(first)) = records(&take()).into_iter().next() else {
        panic!("no animation started")
    };
    NOW.with(|n| n.set(100.7));
    load(&PULSE.replace("opacity: 0.2", "opacity: 0.6"));
    let got = take();
    let Some(Record::Animations(next)) = records(&got).into_iter().next() else {
        panic!("the animator is given the new key frames: {got:?}")
    };
    assert_eq!(next.len(), 1);
    // The same run, 700 ms in: not a restart.
    assert_eq!(next[0].id, first[0].id);
    assert_eq!(next[0].elapsed, 700.0);
    let last = next[0].tracks[0].frames.last().unwrap();
    assert_eq!(last.value, Some(StyleValue::Number(0.6)));
}

#[test]
fn a_state_held_while_the_stylesheet_is_replaced_stays() {
    setup(".a { opacity: 1; } .a:active { opacity: 0.5; }");
    let (root, a) = one("a");
    unsafe {
        // The finger goes down on the view (bit 1: `:active`).
        nuc_node_set_state(a, 1, true);
        NLSolve(root, 300.0, 600.0);
        NLApplyLayout(root);
    }
    assert_eq!(
        painted(&take()).last(),
        Some(&(StyleProp::Opacity, StyleValue::Number(0.5)))
    );
    // An edit while it is held: the pressed rule of the new stylesheet applies at once.
    load(".a { opacity: 1; } .a:active { opacity: 0.3; }");
    assert_eq!(
        painted(&take()),
        [(StyleProp::Opacity, StyleValue::Number(0.3))]
    );
    assert_eq!(unsafe { nuc_node_states(a) } & 1, 1);
}
