//! Motion end to end: CSS loaded through the C API, a class or a state changed, and what the
//! engine sends the host's animator (read back with `css_motion::wire::decode`) beside what it
//! sends the painter. The clock is the test's.

use std::cell::{Cell, RefCell};
use std::ffi::{c_char, c_int, c_void};

use css_motion::wire::Record;
use css_paint::StyleValue;
use css_schema::StyleProp;
use nucss_engine::Node;
use nucss_engine::css_ffi::*;
use nucss_engine::ffi::*;
use nucss_engine::motion_ffi::*;

const VIEW: u16 = 1;

/// What a host received, in order.
#[derive(Clone, Debug, PartialEq)]
enum Got {
    Motion(usize, Vec<Record>),
    Paint(usize, Vec<(StyleProp, StyleValue)>),
}

thread_local! {
    static GOT: RefCell<Vec<Got>> = const { RefCell::new(Vec::new()) };
    static NOW: Cell<f64> = const { Cell::new(100.0) };
    static SCHEDULED: RefCell<Vec<(u8, f64)>> = const { RefCell::new(Vec::new()) };
    static EVENTS: RefCell<Vec<(usize, u8, String, f64)>> = const { RefCell::new(Vec::new()) };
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

/// The last size a view was given.
fn size_of(owner: usize) -> (f32, f32) {
    FRAMES.with(|f| {
        f.borrow()
            .iter()
            .rev()
            .find(|(o, _, _)| *o == owner)
            .map_or((f32::NAN, f32::NAN), |(_, w, h)| (*w, *h))
    })
}

unsafe extern "C" fn now() -> f64 {
    NOW.with(Cell::get)
}

unsafe extern "C" fn motion(owner: *mut c_void, bytes: *const u8, len: usize) {
    let records =
        css_motion::wire::decode(unsafe { std::slice::from_raw_parts(bytes, len) }).unwrap();
    GOT.with(|g| g.borrow_mut().push(Got::Motion(owner as usize, records)));
}

unsafe extern "C" fn schedule(mode: u8, delay: f64) {
    SCHEDULED.with(|s| s.borrow_mut().push((mode, delay)));
}

unsafe extern "C" fn event(n: *mut Node, kind: u8, name: *const c_char, len: usize, elapsed: f64) {
    let name = unsafe { std::slice::from_raw_parts(name.cast::<u8>(), len) };
    EVENTS.with(|e| {
        e.borrow_mut().push((
            n as usize,
            kind,
            String::from_utf8_lossy(name).into_owned(),
            elapsed,
        ));
    });
}

fn load(css: &str) {
    let compiled = css_compiler::compile(&[("app.css", css)]).unwrap_or_else(|e| panic!("{e:?}"));
    let bytes = postcard::to_allocvec(&compiled.sheet).unwrap();
    assert_eq!(
        unsafe { nuc_set_stylesheet(bytes.as_ptr(), bytes.len()) },
        0
    );
}

/// A painter alone: what a host without an animator has.
fn setup_plain(css: &str) {
    nuc_set_painter(Some(paint), Some(resized), Some(text_changed));
    load(css);
    take();
}

/// A painter and an animator.
fn setup(css: &str) {
    nuc_set_animator(Some(now), Some(motion), Some(schedule), Some(event));
    setup_plain(css);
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

fn add(parent: *mut Node, children: &[*mut Node]) {
    for c in children {
        unsafe { NLAppendChild(parent, *c) };
    }
}

fn solve(root: *mut Node) {
    unsafe {
        NLSolve(root, 300.0, 600.0);
        NLApplyLayout(root);
    }
}

fn take() -> Vec<Got> {
    GOT.with(|g| std::mem::take(&mut *g.borrow_mut()))
}

/// One scenario without motion in its stylesheet: a mount, a class change, a reset.
fn plain_scenario() -> Vec<Got> {
    let root = NLCreate(1.0);
    let a = node("a", 1);
    let b = node("b", 2);
    add(root, &[a, b]);
    solve(root);
    set_class(a, "a on");
    solve(root);
    set_class(a, "");
    solve(root);
    take()
}

const PLAIN: &str = ".a { background-color: #ff0000; opacity: 0.5; border-radius: 50%; width: 40px; \
                     height: 40px; } .a.on { opacity: 1; translate: 10px 0; } .b { color: #00ff00; }";

#[test]
fn an_animator_changes_nothing_when_the_stylesheet_declares_no_motion() {
    setup_plain(PLAIN);
    let without = plain_scenario();
    assert!(!without.is_empty());
    // The same on a fresh engine (another thread: the engine is per thread) with an animator.
    let with = std::thread::spawn(|| {
        setup(PLAIN);
        let got = plain_scenario();
        let scheduled = SCHEDULED.with(|s| s.borrow().clone());
        (got, scheduled)
    })
    .join()
    .unwrap();
    assert_eq!(with.0, without);
    assert!(with.0.iter().all(|g| matches!(g, Got::Paint(..))));
    assert!(with.1.is_empty(), "nothing asks for ticks");
}

#[test]
fn reduced_motion_is_a_media_feature() {
    setup(
        ".a { opacity: 1; } \
         @media (prefers-reduced-motion: reduce) { .a { opacity: 0.5; } }",
    );
    let root = NLCreate(1.0);
    let a = node("a", 1);
    add(root, &[a]);
    solve(root);
    assert_eq!(
        take(),
        [Got::Paint(
            1,
            vec![(StyleProp::Opacity, StyleValue::Number(1.0))]
        )]
    );
    // The engine lays out again by itself, as for the color scheme.
    nuc_set_reduced_motion(true);
    assert_eq!(
        take(),
        [Got::Paint(
            1,
            vec![(StyleProp::Opacity, StyleValue::Number(0.5))]
        )]
    );
    // The same value again changes nothing.
    nuc_set_reduced_motion(true);
    assert!(take().is_empty());
    nuc_set_reduced_motion(false);
    assert_eq!(
        take(),
        [Got::Paint(
            1,
            vec![(StyleProp::Opacity, StyleValue::Number(1.0))]
        )]
    );
}

#[test]
fn reduced_motion_costs_nothing_when_no_rule_reads_it() {
    setup(".a { opacity: 1; }");
    let root = NLCreate(1.0);
    let a = node("a", 1);
    add(root, &[a]);
    solve(root);
    take();
    nuc_set_reduced_motion(true);
    assert!(take().is_empty());
}

#[test]
fn the_motion_functions_take_null() {
    nuc_set_animator(None, None, None, None);
    nuc_set_node_animator(None, None, None, None);
    unsafe { nuc_node_set_motion_events(std::ptr::null_mut(), 255) };
    nuc_motion_tick(1.0);
    let n = node("", 1);
    unsafe {
        nuc_node_set_motion_events(n, 4);
        nuc_node_set_motion_events(n, 0);
    }
}

// ---------------------------------------------------------------------------------------------
// Transitions.

use css_motion::wire::{Curve, Transition};

fn at(seconds: f64) {
    NOW.with(|n| n.set(seconds));
}

fn num(v: f32) -> StyleValue {
    StyleValue::Number(v)
}

fn transitions(got: &[Got], owner: usize) -> Vec<Transition> {
    got.iter()
        .filter_map(|g| match g {
            Got::Motion(o, records) if *o == owner => Some(records.clone()),
            _ => None,
        })
        .flatten()
        .filter_map(|r| match r {
            Record::Transition(t) => Some(t),
            _ => None,
        })
        .collect()
}

fn painted(got: &[Got], owner: usize) -> Vec<(StyleProp, StyleValue)> {
    got.iter()
        .filter_map(|g| match g {
            Got::Paint(o, records) if *o == owner => Some(records.clone()),
            _ => None,
        })
        .flatten()
        .collect()
}

/// A root with one `.a` view (owner 1), laid out once and its first paint taken.
fn one(class: &str) -> (*mut Node, *mut Node) {
    let root = NLCreate(1.0);
    let a = node(class, 1);
    add(root, &[a]);
    solve(root);
    (root, a)
}

const FADE: &str =
    ".a { opacity: 1; transition: opacity 200ms linear 50ms; } .a.on { opacity: 0.25; }";

#[test]
fn a_class_change_starts_a_transition_before_its_paint() {
    setup(FADE);
    let (root, a) = one("a");
    // The first style has no before-change style: plain paint.
    assert_eq!(
        take(),
        [Got::Paint(1, vec![(StyleProp::Opacity, num(1.0))])]
    );
    set_class(a, "a on");
    solve(root);
    assert_eq!(
        take(),
        [
            Got::Motion(
                1,
                vec![Record::Transition(Transition {
                    style: StyleProp::Opacity,
                    duration: 200.0,
                    delay: 50.0,
                    curve: Curve::Cubic([0.0, 0.0, 1.0, 1.0]),
                    from: None,
                    velocity: Vec::new(),
                })]
            ),
            Got::Paint(1, vec![(StyleProp::Opacity, num(0.25))]),
        ]
    );
    // Nothing changed: nothing goes out.
    solve(root);
    assert!(take().is_empty());
}

#[test]
fn without_an_animator_the_same_change_is_plain_paint() {
    setup_plain(FADE);
    let (root, a) = one("a");
    take();
    set_class(a, "a on");
    solve(root);
    assert_eq!(
        take(),
        [Got::Paint(1, vec![(StyleProp::Opacity, num(0.25))])]
    );
}

#[test]
fn going_back_in_flight_is_shortened() {
    setup(".a { opacity: 1; transition: opacity 1s linear; } .a.on { opacity: 0; }");
    let (root, a) = one("a");
    take();
    at(10.0);
    set_class(a, "a on");
    solve(root);
    assert_eq!(transitions(&take(), 1)[0].duration, 1000.0);
    // 300 ms in, back: 300 ms.
    at(10.3);
    set_class(a, "a");
    solve(root);
    let got = take();
    let back = &transitions(&got, 1)[0];
    assert!((back.duration - 300.0).abs() < 1e-2, "{}", back.duration);
    assert_eq!(painted(&got, 1), [(StyleProp::Opacity, num(1.0))]);
    // After it ended, forward again is the whole second.
    at(20.0);
    set_class(a, "a on");
    solve(root);
    assert_eq!(transitions(&take(), 1)[0].duration, 1000.0);
}

#[test]
fn a_state_change_transitions_too() {
    setup(
        ".a { background-color: #ff0000; transition: background-color 150ms; } .a:active { background-color: #0000ff; }",
    );
    let (_root, a) = one("a");
    take();
    // The native observer's call lays out by itself.
    unsafe { nuc_node_set_state(a, 1, true) };
    let got = take();
    let t = transitions(&got, 1);
    assert_eq!(t.len(), 1);
    assert_eq!(
        (t[0].style, t[0].duration),
        (StyleProp::BackgroundColor, 150.0)
    );
    assert_eq!(t[0].curve, Curve::EASE);
    assert_eq!(painted(&got, 1).len(), 1);
}

#[test]
fn only_the_styles_a_transition_names_animate() {
    setup(
        ".a { opacity: 1; background-color: #ff0000; transition: opacity 200ms; } \
         .a.on { opacity: 0.5; background-color: #00ff00; }",
    );
    let (root, a) = one("a");
    take();
    set_class(a, "a on");
    solve(root);
    let got = take();
    let t = transitions(&got, 1);
    assert_eq!(t.len(), 1);
    assert_eq!(t[0].style, StyleProp::Opacity);
    // Both values are painted; the color at once.
    assert_eq!(painted(&got, 1).len(), 2);
}

#[test]
fn all_covers_what_a_compositor_animates_and_keywords_jump() {
    setup(
        ".a { opacity: 1; background-color: #ff0000; mix-blend-mode: normal; transition: all 200ms; } \
         .a.on { opacity: 0.5; background-color: #00ff00; mix-blend-mode: multiply; }",
    );
    let (root, a) = one("a");
    take();
    set_class(a, "a on");
    solve(root);
    let got = take();
    let mut styles: Vec<_> = transitions(&got, 1).iter().map(|t| t.style).collect();
    styles.sort_by_key(|p| p.code());
    assert_eq!(styles, [StyleProp::BackgroundColor, StyleProp::Opacity]);
    assert_eq!(painted(&got, 1).len(), 3);
}

#[test]
fn a_property_becoming_undeclared_transitions_to_the_views_own_value() {
    setup(".a { transition: opacity 200ms; } .a.on { opacity: 0.5; }");
    let (root, a) = one("a");
    assert!(take().is_empty());
    set_class(a, "a on");
    solve(root);
    let got = take();
    assert_eq!(transitions(&got, 1).len(), 1);
    assert_eq!(painted(&got, 1), [(StyleProp::Opacity, num(0.5))]);
    at(200.0);
    set_class(a, "a");
    solve(root);
    let got = take();
    assert_eq!(transitions(&got, 1).len(), 1);
    assert_eq!(painted(&got, 1), [(StyleProp::Opacity, StyleValue::Null)]);
}

#[test]
fn losing_the_transition_property_in_flight_cancels() {
    setup(
        ".a { opacity: 1; transition: opacity 1s; } .a.on { opacity: 0; } \
         .a.still { transition: none; }",
    );
    let (root, a) = one("a");
    take();
    at(5.0);
    set_class(a, "a on");
    solve(root);
    take();
    // The value stays, the transition goes: a Cancel and no paint.
    at(5.4);
    set_class(a, "a on still");
    solve(root);
    assert_eq!(
        take(),
        [Got::Motion(1, vec![Record::Cancel(StyleProp::Opacity)])]
    );
    // And with a change of the value: the Cancel, then the value.
    at(6.0);
    set_class(a, "a");
    solve(root);
    assert_eq!(transitions(&take(), 1).len(), 1);
    at(6.2);
    set_class(a, "a on still");
    solve(root);
    assert_eq!(
        take(),
        [
            Got::Motion(1, vec![Record::Cancel(StyleProp::Opacity)]),
            Got::Paint(1, vec![(StyleProp::Opacity, num(0.0))])
        ]
    );
    // Nothing runs any more: a change without a transition is plain paint.
    at(6.3);
    set_class(a, "a still");
    solve(root);
    assert_eq!(
        take(),
        [Got::Paint(1, vec![(StyleProp::Opacity, num(1.0))])]
    );
}

#[test]
fn alike_nodes_share_a_style_and_keep_their_own_transitions() {
    setup(".a { opacity: 1; transition: opacity 1s linear; } .a.on { opacity: 0; }");
    let root = NLCreate(1.0);
    let nodes: Vec<_> = (1..=3).map(|i| node("a", i)).collect();
    add(root, &nodes);
    solve(root);
    take();
    // The second one starts early.
    at(1.0);
    set_class(nodes[1], "a on");
    solve(root);
    assert_eq!(transitions(&take(), 2).len(), 1);
    // 400 ms later the others go on and it goes back.
    at(1.4);
    set_class(nodes[0], "a on");
    set_class(nodes[2], "a on");
    set_class(nodes[1], "a");
    solve(root);
    let got = take();
    assert_eq!(transitions(&got, 1)[0].duration, 1000.0);
    assert_eq!(transitions(&got, 3)[0].duration, 1000.0);
    assert!((transitions(&got, 2)[0].duration - 400.0).abs() < 1e-2);
}

#[test]
fn a_node_whose_rules_declare_no_motion_gets_none() {
    setup(".a { opacity: 1; transition: opacity 1s; } .b { opacity: 1; } .on { opacity: 0.5; }");
    let root = NLCreate(1.0);
    let a = node("a", 1);
    let b = node("b", 2);
    add(root, &[a, b]);
    solve(root);
    take();
    set_class(a, "a on");
    set_class(b, "b on");
    solve(root);
    let got = take();
    assert_eq!(transitions(&got, 1).len(), 1);
    assert!(transitions(&got, 2).is_empty());
    assert_eq!(painted(&got, 2), [(StyleProp::Opacity, num(0.5))]);
}

#[test]
fn a_value_from_an_inherited_custom_property_transitions() {
    setup(
        ".theme { --bg: #ff0000; } .theme.dark { --bg: #0000ff; } \
         .a { background-color: var(--bg); transition: background-color 300ms; }",
    );
    let root = NLCreate(1.0);
    let theme = node("theme", 9);
    let a = node("a", 1);
    add(root, &[theme]);
    add(theme, &[a]);
    solve(root);
    take();
    set_class(theme, "theme dark");
    solve(root);
    let got = take();
    assert_eq!(transitions(&got, 1).len(), 1);
    assert_eq!(painted(&got, 1).len(), 1);
}

#[test]
fn the_inline_style_doesnt_transition() {
    setup(FADE);
    let (root, a) = one("a");
    take();
    // The `style` prop sets opacity: CSS leaves it, and nothing of it animates.
    let names = "opacity";
    unsafe { nuc_node_set_inline_paint(a, names.as_ptr().cast(), names.len()) };
    solve(root);
    take();
    set_class(a, "a on");
    solve(root);
    assert!(take().is_empty());
}

#[test]
fn percent_radii_transition_with_the_style_not_with_the_size() {
    setup(
        ".a { width: 100px; height: 100px; border-radius: 10%; background-color: #ff0000; \
              transition: border-radius 300ms; } \
         .a.on { border-radius: 50%; } .a.big { width: 200px; }",
    );
    let (root, a) = one("a");
    take();
    // The style changes: the used radii come with the box, and they transition.
    set_class(a, "a on");
    solve(root);
    let got = take();
    let t = transitions(&got, 1);
    assert_eq!(t.len(), 4, "{got:?}");
    assert!(t.iter().all(|t| t.style.is_radius() && t.duration == 300.0));
    assert_eq!(painted(&got, 1).len(), 4);
    assert!(
        matches!(&got[0], Got::Motion(..)) && matches!(&got[1], Got::Paint(..)),
        "the records come first: {got:?}"
    );
    // A new size alone: the same percentage, new used radii, no transition.
    at(500.0);
    set_class(a, "a on big");
    solve(root);
    let got = take();
    assert!(transitions(&got, 1).is_empty(), "{got:?}");
    assert!(!painted(&got, 1).is_empty());
}

#[test]
fn a_box_dependent_first_paint_doesnt_transition() {
    setup(".a { width: 100px; height: 100px; border-radius: 50%; transition: all 300ms; }");
    let (_root, _a) = one("a");
    let got = take();
    assert!(transitions(&got, 1).is_empty());
    assert_eq!(painted(&got, 1).len(), 4);
}

#[test]
fn a_discrete_value_waits_for_its_flip() {
    setup(
        ".a { mix-blend-mode: normal; transition: mix-blend-mode 200ms linear allow-discrete; } \
         .a.on { mix-blend-mode: multiply; }",
    );
    let (root, a) = one("a");
    take();
    SCHEDULED.with(|s| s.borrow_mut().clear());
    at(3.0);
    set_class(a, "a on");
    solve(root);
    // Nothing yet; the engine asks to be woken at half time.
    assert!(take().is_empty());
    let scheduled = SCHEDULED.with(|s| std::mem::take(&mut *s.borrow_mut()));
    assert_eq!(scheduled.len(), 1);
    assert_eq!(scheduled[0].0, 2);
    assert!((scheduled[0].1 - 0.1).abs() < 1e-3);
    // Too early: nothing, and the wake is asked for again.
    nuc_motion_tick(3.05);
    assert!(take().is_empty());
    let scheduled = SCHEDULED.with(|s| std::mem::take(&mut *s.borrow_mut()));
    assert_eq!(scheduled.len(), 1);
    assert!((scheduled[0].1 - 0.05).abs() < 1e-3);
    // The flip.
    nuc_motion_tick(3.1001);
    let got = take();
    assert_eq!(painted(&got, 1).len(), 1);
    assert_eq!(painted(&got, 1)[0].0, StyleProp::MixBlendMode);
    assert!(
        SCHEDULED.with(|s| s.borrow().is_empty()),
        "nothing left to wake for"
    );
}

#[test]
fn a_discrete_value_taken_back_before_its_flip_never_goes_out() {
    setup(
        ".a { mix-blend-mode: normal; transition: mix-blend-mode 200ms linear allow-discrete; } \
         .a.on { mix-blend-mode: multiply; }",
    );
    let (root, a) = one("a");
    take();
    at(3.0);
    set_class(a, "a on");
    solve(root);
    SCHEDULED.with(|s| s.borrow_mut().clear());
    at(3.04);
    set_class(a, "a");
    solve(root);
    assert!(take().is_empty());
    assert_eq!(
        SCHEDULED.with(|s| std::mem::take(&mut *s.borrow_mut())),
        [(0, 0.0)],
        "the wake is called off"
    );
    nuc_motion_tick(4.0);
    assert!(take().is_empty());
}

#[test]
fn a_destroyed_node_holds_nothing() {
    setup(
        ".a { mix-blend-mode: normal; transition: mix-blend-mode 200ms allow-discrete; } \
         .a.on { mix-blend-mode: multiply; }",
    );
    let (root, a) = one("a");
    take();
    set_class(a, "a on");
    solve(root);
    unsafe {
        NLRemoveChild(root, a);
        NLDestroy(a);
    }
    nuc_motion_tick(1000.0);
    assert!(take().is_empty());
}

#[test]
fn a_discrete_value_of_a_child_flips_after_its_ancestors_class_changed() {
    setup(
        // The radius makes the boxes' paint wait for the layout: the flip is decided there.
        ".stage { padding: 4px; } \
         .b { width: 80px; height: 48px; border-radius: 8px; mix-blend-mode: normal; } \
         .jump { transition: mix-blend-mode 1s; } \
         .flip { transition: mix-blend-mode 1s linear allow-discrete; } \
         .on .b { mix-blend-mode: multiply; }",
    );
    let root = NLCreate(1.0);
    let stage = node("stage", 9);
    let jump = node("b jump", 1);
    let flip = node("b flip", 2);
    add(root, &[stage]);
    add(stage, &[jump, flip]);
    solve(root);
    take();
    SCHEDULED.with(|s| s.borrow_mut().clear());
    at(7.0);
    set_class(stage, "stage on");
    solve(root);
    // The wake is asked for by this solve, not by a later one.
    assert_eq!(
        SCHEDULED.with(|s| std::mem::take(&mut *s.borrow_mut())),
        [(2, 0.5)]
    );
    // A second solve of the same commit (NitroUI lays out more than one root) changes nothing.
    solve(root);
    let got = take();
    assert_eq!(painted(&got, 1).len(), 1);
    assert!(painted(&got, 2).is_empty());
    assert!(SCHEDULED.with(|s| s.borrow().is_empty()));
    nuc_motion_tick(7.5);
    assert_eq!(painted(&take(), 2).len(), 1);
}

// ---------------------------------------------------------------------------------------------
// Keyframe animations.

use css_motion::wire::Animation;

fn animations(got: &[Got], owner: usize) -> Vec<Vec<Animation>> {
    got.iter()
        .filter_map(|g| match g {
            Got::Motion(o, records) if *o == owner => Some(records.clone()),
            _ => None,
        })
        .flatten()
        .filter_map(|r| match r {
            Record::Animations(list) => Some(list),
            _ => None,
        })
        .collect()
}

const PULSE: &str = "@keyframes pulse { from { opacity: 1 } 50% { opacity: 0.2 } to { opacity: 1 } } \
                     .a { animation: pulse 2s linear 100ms infinite alternate both; } .still { opacity: 1; }";

#[test]
fn an_animation_starts_with_the_first_style() {
    setup(PULSE);
    let (root, _a) = one("a");
    let got = take();
    let lists = animations(&got, 1);
    assert_eq!(lists.len(), 1, "{got:?}");
    let a = &lists[0][0];
    assert_eq!(
        (
            a.name.as_str(),
            a.duration,
            a.delay,
            a.iterations,
            a.paused,
            a.elapsed
        ),
        ("pulse", 2000.0, 100.0, -1.0, false, 0.0)
    );
    assert_eq!(a.direction, css_schema::AnimationDirection::Alternate);
    assert_eq!(a.fill, css_schema::FillMode::Both);
    assert_eq!(a.tracks.len(), 1);
    assert_eq!(a.tracks[0].style, StyleProp::Opacity);
    let frames: Vec<_> = a.tracks[0]
        .frames
        .iter()
        .map(|f| (f.offset, f.value.clone()))
        .collect();
    assert_eq!(
        frames,
        [
            (0.0, Some(num(1.0))),
            (0.5, Some(num(0.2))),
            (1.0, Some(num(1.0)))
        ]
    );
    assert!(
        a.tracks[0]
            .frames
            .iter()
            .all(|f| f.curve == Curve::Cubic([0.0, 0.0, 1.0, 1.0]))
    );
    // Nothing changed: the list isn't sent again.
    solve(root);
    assert!(take().is_empty());
}

/// A running animation's duration read from a custom property a state rule declares follows
/// the state, as CSS Animations 1 §3 says for a changed `animation-*`: the same run, its new
/// timing; another element's animation is untouched.
#[test]
fn an_animation_duration_from_a_state_rules_custom_property_follows_the_state() {
    setup(
        "@keyframes enter { from { opacity: 0 } } \
         .a:active { --d: 75ms; } .a { animation: enter var(--d, 150ms); } \
         .card { animation: enter var(--d, 150ms); }",
    );
    let root = NLCreate(1.0);
    let a = node("a", 1);
    let card = node("card", 2);
    add(root, &[a, card]);
    solve(root);
    let got = take();
    let first = animations(&got, 1)[0][0].clone();
    assert_eq!(first.duration, 150.0);
    assert_eq!(animations(&got, 2)[0][0].duration, 150.0);
    at(0.05);
    unsafe { nuc_node_set_state(a, 1, true) };
    let got = take();
    let pressed = animations(&got, 1);
    assert_eq!(pressed.len(), 1, "{got:?}");
    assert_eq!(pressed[0][0].duration, 75.0);
    assert_eq!(pressed[0][0].id, first.id, "the same run");
    assert!(animations(&got, 2).is_empty(), "{got:?}");
    unsafe { nuc_node_set_state(a, 1, false) };
    let got = take();
    assert_eq!(animations(&got, 1)[0][0].duration, 150.0);
}

#[test]
fn a_name_that_leaves_stops_and_one_that_returns_restarts() {
    setup(PULSE);
    let (root, a) = one("a");
    let first = animations(&take(), 1)[0][0].id;
    at(101.0);
    set_class(a, "still");
    solve(root);
    let got = take();
    assert_eq!(
        animations(&got, 1),
        [vec![]],
        "an empty list stops them: {got:?}"
    );
    at(102.0);
    set_class(a, "a");
    solve(root);
    let again = animations(&take(), 1);
    assert_eq!(again[0].len(), 1);
    assert_ne!(again[0][0].id, first, "a restart is a new run");
    assert_eq!(again[0][0].elapsed, 0.0);
}

#[test]
fn alike_nodes_share_the_key_frames_and_run_their_own_animations() {
    setup(PULSE);
    let root = NLCreate(1.0);
    let nodes: Vec<_> = (1..=3).map(|i| node("a", i)).collect();
    add(root, &nodes);
    solve(root);
    let got = take();
    let ids: Vec<u32> = (1..=3).map(|o| animations(&got, o)[0][0].id).collect();
    assert!(ids[0] != ids[1] && ids[1] != ids[2]);
    assert_eq!(
        animations(&got, 1)[0][0].tracks,
        animations(&got, 3)[0][0].tracks
    );
}

#[test]
fn without_an_animator_no_animation_is_sent() {
    setup_plain(PULSE);
    let (_root, _a) = one("a");
    assert!(take().iter().all(|g| matches!(g, Got::Paint(..))));
}

#[test]
fn key_frames_read_the_nodes_custom_properties_and_implicit_ends() {
    setup(
        "@keyframes tint { 40% { background-color: var(--hot); animation-timing-function: ease-in } } \
         .a { --hot: #ff0000; background-color: #0000ff; animation: tint 1s; } \
         .a.cool { --hot: #00ff00; }",
    );
    let (root, a) = one("a");
    let got = take();
    let run = animations(&got, 1)[0][0].clone();
    let frames = &run.tracks[0].frames;
    assert_eq!(run.tracks[0].style, StyleProp::BackgroundColor);
    // No `from` and no `to`: the element's own value at both ends.
    assert_eq!(
        frames
            .iter()
            .map(|f| (f.offset, f.value.is_some()))
            .collect::<Vec<_>>(),
        [(0.0, false), (0.4, true), (1.0, false)]
    );
    assert_eq!(
        frames[1].value,
        Some(StyleValue::Rgba {
            r: 255,
            g: 0,
            b: 0,
            a: 255
        })
    );
    assert_eq!(frames[1].curve, Curve::Cubic([0.42, 0.0, 1.0, 1.0]));
    assert_eq!(frames[0].curve, Curve::EASE);
    // The variable changes: the same run, new key frames.
    at(100.3);
    set_class(a, "a cool");
    solve(root);
    let got = take();
    let next = &animations(&got, 1)[0][0];
    assert_eq!(next.id, run.id);
    assert!((next.elapsed - 300.0).abs() < 0.5, "{}", next.elapsed);
    assert_eq!(
        next.tracks[0].frames[1].value,
        Some(StyleValue::Rgba {
            r: 0,
            g: 255,
            b: 0,
            a: 255
        })
    );
}

#[test]
fn the_keyframes_rule_of_a_name_is_chosen_by_media_and_order() {
    setup(
        "@keyframes k { to { opacity: 0.1 } } \
         @keyframes k { to { opacity: 0.2 } } \
         @media (prefers-reduced-motion: reduce) { @keyframes k { to { opacity: 0.9 } } } \
         .a { animation: k 1s; }",
    );
    let (_root, _a) = one("a");
    let to = |got: &[Got]| animations(got, 1)[0][0].tracks[0].frames[1].value.clone();
    // The later rule of the name; the one under a condition that doesn't hold is out.
    assert_eq!(to(&take()), Some(num(0.2)));
    nuc_set_reduced_motion(true);
    assert_eq!(to(&take()), Some(num(0.9)));
}

#[test]
fn key_frames_in_percent_of_the_box_come_with_the_frame_and_follow_it() {
    setup(
        "@keyframes slide { to { translate: 100% 0 } } \
         .a { width: 120px; height: 40px; animation: slide 1s; } .a.wide { width: 200px; }",
    );
    let (root, a) = one("a");
    let got = take();
    let run = animations(&got, 1)[0][0].clone();
    let x = |a: &Animation| match &a.tracks[0].frames[1].value {
        Some(StyleValue::Transform3(fns)) => fns[0].args()[0],
        other => panic!("a translate: {other:?}"),
    };
    assert_eq!(run.tracks[0].style, StyleProp::Translate);
    assert_eq!(x(&run), 120.0);
    // A new size: the same run, the key frame at the new width.
    at(100.5);
    set_class(a, "a wide");
    solve(root);
    let got = take();
    let next = &animations(&got, 1)[0][0];
    assert_eq!((next.id, x(next)), (run.id, 200.0));
}

#[test]
fn pausing_and_resuming_keep_the_run() {
    setup(
        "@keyframes k { to { opacity: 0 } } .a { animation: k 4s linear; } \
         .a.paused { animation-play-state: paused; }",
    );
    let (root, a) = one("a");
    let id = animations(&take(), 1)[0][0].id;
    at(101.0);
    set_class(a, "a paused");
    solve(root);
    let got = take();
    let p = &animations(&got, 1)[0][0];
    assert_eq!((p.id, p.paused), (id, true));
    assert!((p.elapsed - 1000.0).abs() < 0.5);
    // Two seconds paused don't count.
    at(103.0);
    set_class(a, "a");
    solve(root);
    let got = take();
    let r = &animations(&got, 1)[0][0];
    assert_eq!((r.id, r.paused), (id, false));
    assert!((r.elapsed - 1000.0).abs() < 0.5, "{}", r.elapsed);
}

#[test]
fn an_animation_without_a_keyframes_rule_sends_nothing() {
    setup(".a { animation: nowhere 1s; opacity: 0.5; }");
    let (_root, _a) = one("a");
    assert!(take().iter().all(|g| matches!(g, Got::Paint(..))));
}

// ---------------------------------------------------------------------------------------------
// `@starting-style` and `display`.

const ENTER: &str =
    ".a { opacity: 1; transition: opacity 300ms; } @starting-style { .a { opacity: 0; } }";

#[test]
fn a_new_node_transitions_from_its_starting_style() {
    setup(ENTER);
    let (_root, _a) = one("a");
    let got = take();
    let t = transitions(&got, 1);
    assert_eq!(t.len(), 1, "{got:?}");
    assert_eq!(
        (t[0].style, t[0].duration, t[0].from.clone()),
        (StyleProp::Opacity, 300.0, Some(num(0.0)))
    );
    assert_eq!(painted(&got, 1), [(StyleProp::Opacity, num(1.0))]);
    assert!(matches!(&got[0], Got::Motion(..)), "{got:?}");
}

#[test]
fn a_starting_style_without_a_transition_does_nothing() {
    setup(".a { opacity: 1; } @starting-style { .a { opacity: 0; } }");
    let (_root, _a) = one("a");
    assert_eq!(
        take(),
        [Got::Paint(1, vec![(StyleProp::Opacity, num(1.0))])]
    );
}

#[test]
fn a_starting_value_of_a_style_the_node_doesnt_declare() {
    setup(".a { transition: opacity 300ms; } @starting-style { .a { opacity: 0; } }");
    let (_root, _a) = one("a");
    let got = take();
    assert_eq!(transitions(&got, 1)[0].from, Some(num(0.0)));
    // To the view's own value: the paint says so.
    assert_eq!(painted(&got, 1), [(StyleProp::Opacity, StyleValue::Null)]);
}

#[test]
fn a_starting_style_in_percent_of_the_box() {
    setup(
        ".a { width: 100px; height: 40px; translate: 0 0; transition: translate 300ms; } \
         @starting-style { .a { translate: 0 -100%; } }",
    );
    let (_root, _a) = one("a");
    let got = take();
    let t = transitions(&got, 1);
    assert_eq!(t.len(), 1, "{got:?}");
    match &t[0].from {
        Some(StyleValue::Transform3(fns)) => assert_eq!(fns[0].args(), [0.0, -40.0, 0.0]),
        other => panic!("a translate: {other:?}"),
    }
}

#[test]
fn a_starting_rule_may_read_a_state() {
    setup(
        ".a { opacity: 1; transition: opacity 300ms; } \
         @starting-style { .a:hover { opacity: 0; } .a { opacity: 0.5; } }",
    );
    let (_root, _a) = one("a");
    // Not hovered: the plain starting rule.
    assert_eq!(transitions(&take(), 1)[0].from, Some(num(0.5)));
}

const HIDE: &str = ".a { width: 50px; height: 20px; opacity: 1; \
                         transition: opacity 300ms linear, display 300ms allow-discrete; } \
                    .a.gone { opacity: 0; display: none; } \
                    @starting-style { .a { opacity: 0; } }";

#[test]
fn a_box_leaving_with_a_display_transition_stays_for_its_time() {
    setup(HIDE);
    let (root, a) = one("a");
    take();
    SCHEDULED.with(|s| s.borrow_mut().clear());
    assert_eq!(size_of(1), (50.0, 20.0));
    at(110.0);
    set_class(a, "a gone");
    solve(root);
    let got = take();
    // Its opacity animates; its box stays.
    assert_eq!(transitions(&got, 1).len(), 1);
    assert_eq!(painted(&got, 1), [(StyleProp::Opacity, num(0.0))]);
    assert_eq!(size_of(1), (50.0, 20.0));
    let scheduled = SCHEDULED.with(|s| std::mem::take(&mut *s.borrow_mut()));
    assert_eq!(scheduled.len(), 1);
    assert!(scheduled[0].0 == 2 && (scheduled[0].1 - 0.3).abs() < 1e-6);
    // Another solve in between changes nothing.
    at(110.1);
    solve(root);
    assert_eq!(size_of(1), (50.0, 20.0));
    // Its time is over: the engine lays out by itself and the box is gone.
    nuc_motion_tick(110.3001);
    assert_eq!(size_of(1), (0.0, 0.0));
    assert!(SCHEDULED.with(|s| s.borrow().iter().all(|(m, _)| *m == 0)));
}

#[test]
fn a_box_shown_again_in_its_leaving_time_never_leaves() {
    setup(HIDE);
    let (root, a) = one("a");
    take();
    at(110.0);
    set_class(a, "a gone");
    solve(root);
    take();
    at(110.1);
    set_class(a, "a");
    solve(root);
    // It was rendered all along: an ordinary reversal, not an entry.
    let got = take();
    let t = transitions(&got, 1);
    assert_eq!(t.len(), 1);
    assert_eq!(t[0].from, None);
    assert!((t[0].duration - 100.0).abs() < 1e-2, "{}", t[0].duration);
    nuc_motion_tick(111.0);
    assert_eq!(size_of(1), (50.0, 20.0));
}

#[test]
fn a_box_back_from_display_none_enters_again() {
    setup(HIDE);
    let (root, a) = one("a");
    take();
    at(110.0);
    set_class(a, "a gone");
    solve(root);
    nuc_motion_tick(110.4);
    assert_eq!(size_of(1), (0.0, 0.0));
    take();
    at(120.0);
    set_class(a, "a");
    solve(root);
    let got = take();
    let t = transitions(&got, 1);
    assert_eq!(t.len(), 1, "{got:?}");
    assert_eq!((t[0].from.clone(), t[0].duration), (Some(num(0.0)), 300.0));
    assert_eq!(painted(&got, 1), [(StyleProp::Opacity, num(1.0))]);
    assert_eq!(size_of(1), (50.0, 20.0));
}

#[test]
fn display_none_without_a_display_transition_is_at_once_and_stops_motion() {
    setup(
        "@keyframes k { to { opacity: 0.5 } } \
         .a { width: 50px; height: 20px; opacity: 1; transition: opacity 1s; animation: k 2s infinite; } \
         .a.dim { opacity: 0.3; } .a.gone { display: none; }",
    );
    let (root, a) = one("a");
    let first = animations(&take(), 1)[0][0].id;
    at(110.0);
    set_class(a, "a dim");
    solve(root);
    assert_eq!(transitions(&take(), 1).len(), 1);
    at(110.2);
    set_class(a, "a dim gone");
    solve(root);
    let got = take();
    assert_eq!(size_of(1), (0.0, 0.0));
    // The running transition is cancelled and the animations stop.
    assert!(
        got.iter().any(
            |g| matches!(g, Got::Motion(1, r) if r.contains(&Record::Cancel(StyleProp::Opacity)))
        ),
        "{got:?}"
    );
    assert_eq!(animations(&got, 1), [vec![]]);
    // Shown again: no transition (nothing to come from), the animation from its start.
    at(111.0);
    set_class(a, "a");
    solve(root);
    let got = take();
    assert!(transitions(&got, 1).is_empty(), "{got:?}");
    let again = animations(&got, 1);
    assert_eq!(again[0].len(), 1);
    assert!(again[0][0].id != first && again[0][0].elapsed == 0.0);
}

// ---------------------------------------------------------------------------------------------
// Layout properties: laid out at every frame.

fn scheduled() -> Vec<(u8, f64)> {
    SCHEDULED.with(|s| std::mem::take(&mut *s.borrow_mut()))
}

fn frames_delivered() -> usize {
    FRAMES.with(|f| std::mem::take(&mut *f.borrow_mut()).len())
}

const GROW: &str = ".a { width: 100px; height: 20px; transition: width 1s linear; } .a.w { width: 300px; } \
                    .b { width: 40px; height: 10px; }";

#[test]
fn a_width_transition_is_laid_out_frame_by_frame() {
    setup(GROW);
    let (root, a) = one("a");
    take();
    scheduled();
    at(200.0);
    set_class(a, "a w");
    solve(root);
    // Nothing for the painter or the animator: the engine moves the box itself.
    assert!(take().is_empty());
    assert_eq!(size_of(1), (100.0, 20.0));
    assert_eq!(scheduled(), [(1, 0.0)], "a tick at every frame");
    nuc_motion_tick(200.25);
    assert_eq!(size_of(1), (150.0, 20.0));
    nuc_motion_tick(200.5);
    assert_eq!(size_of(1), (200.0, 20.0));
    // A solve between frames (a commit that doesn't restyle it) leaves it where the last
    // frame put it; the frames go on.
    at(200.6);
    solve(root);
    assert_eq!(size_of(1), (200.0, 20.0));
    assert!(scheduled().is_empty());
    nuc_motion_tick(201.0);
    assert_eq!(size_of(1), (300.0, 20.0));
    assert_eq!(
        scheduled(),
        [(0, 0.0)],
        "the frames stop with the last transition"
    );
    // A late tick changes nothing.
    FRAMES.with(|f| f.borrow_mut().clear());
    nuc_motion_tick(202.0);
    assert_eq!(frames_delivered(), 0);
}

#[test]
fn a_layout_transition_reverses_from_where_it_is() {
    setup(GROW);
    let (root, a) = one("a");
    at(200.0);
    set_class(a, "a w");
    solve(root);
    nuc_motion_tick(200.4);
    assert_eq!(size_of(1), (180.0, 20.0));
    // Back at 40 %: 400 ms from 180.
    at(200.4);
    set_class(a, "a");
    solve(root);
    assert_eq!(size_of(1), (180.0, 20.0));
    nuc_motion_tick(200.6);
    assert_eq!(size_of(1), (140.0, 20.0));
    nuc_motion_tick(200.8);
    assert_eq!(size_of(1), (100.0, 20.0));
}

#[test]
fn only_what_the_moving_box_moves_is_delivered() {
    setup(
        ".col { display: flex; flex-direction: column; width: 200px; } \
         .a { height: 20px; transition: height 1s linear; } .a.tall { height: 120px; } \
         .b { height: 10px; } .side { width: 50px; height: 50px; }",
    );
    let root = NLCreate(1.0);
    let col = node("col", 9);
    let a = node("a", 1);
    let after = node("b", 2);
    let side = node("side", 3);
    let inside = node("b", 4);
    add(root, &[col, side]);
    add(col, &[a, after]);
    add(side, &[inside]);
    solve(root);
    at(200.0);
    set_class(a, "a tall");
    solve(root);
    FRAMES.with(|f| f.borrow_mut().clear());
    nuc_motion_tick(200.5);
    assert_eq!(size_of(1), (200.0, 70.0));
    // The column grows with it; the box after it moves; the other subtree is left alone.
    let delivered: Vec<usize> = FRAMES.with(|f| f.borrow().iter().map(|(o, _, _)| *o).collect());
    assert!(delivered.contains(&1) && delivered.contains(&9) && delivered.contains(&2));
    assert!(!delivered.contains(&4), "{delivered:?}");
}

#[test]
fn what_cant_be_interpolated_changes_at_once() {
    setup(
        ".a { width: auto; height: 20px; transition: width 1s, height 1s; } \
         .a.px { width: 120px; } .a.fit { width: fit-content; }",
    );
    let (root, a) = one("a");
    scheduled();
    at(200.0);
    // `auto` to a length.
    set_class(a, "a px");
    solve(root);
    assert_eq!(size_of(1).0, 120.0);
    // A length to a sizing keyword.
    set_class(a, "a fit");
    solve(root);
    assert_eq!(size_of(1).0, 0.0);
    assert!(scheduled().is_empty(), "no frames were asked for");
}

const MIXED: &str = ".a { width: 100px; height: 20px; transition: width 1s linear; } \
                     .a.pc { width: 50%; } .a.big { width: 200px; } \
                     .c { width: calc(100% - 20px); height: 20px; transition: width 1s linear; } \
                     .c.px { width: 50px; } \
                     .m { width: min(100%, 400px); height: 20px; transition: width 1s linear; } \
                     .m.px { width: 200px; }";

#[test]
fn a_length_and_a_percentage_interpolate_as_a_calc() {
    // CSS Values 4 §3.4.2: 100px to 50% is calc(100px × (1 − p) + 50% × p), of a 300 pt root.
    setup(MIXED);
    let (root, a) = one("a");
    at(200.0);
    set_class(a, "a pc");
    solve(root);
    assert_eq!(size_of(1).0, 100.0);
    nuc_motion_tick(200.25);
    // calc(75px + 12.5%) is 112.5 pt, 37.5 pt short of its end (50 % = 150 pt): laid out a whole
    // number of points from the end at one pixel per pt, 150 − 38.
    assert_eq!(
        size_of(1).0,
        150.0 - (150.0f32 - (75.0 + 0.125 * 300.0)).round()
    );
    nuc_motion_tick(200.5);
    assert_eq!(size_of(1).0, 50.0 + 0.25 * 300.0);
    // The percentage is of the containing block as it is at each layout, not as it was when
    // the transition started.
    at(200.5);
    unsafe {
        NLSolve(root, 400.0, 600.0);
        NLApplyLayout(root);
    }
    assert_eq!(size_of(1).0, 50.0 + 0.25 * 400.0);
    solve(root);
    nuc_motion_tick(201.0);
    assert_eq!(size_of(1).0, 150.0);
}

#[test]
fn a_calc_interpolates_with_a_length() {
    setup(MIXED);
    // calc(100% − 20px) to 50px: 280 to 50.
    let (root, c) = one("c");
    assert_eq!(size_of(1).0, 280.0);
    at(200.0);
    set_class(c, "c px");
    solve(root);
    nuc_motion_tick(200.5);
    assert_eq!(size_of(1).0, 165.0);
    nuc_motion_tick(201.0);
    assert_eq!(size_of(1).0, 50.0);
    // min(100%, 400px), 300 here, to 200px: no single line, a sum of the two by their shares.
    setup(MIXED);
    let (root, m) = one("m");
    assert_eq!(size_of(1).0, 300.0);
    at(300.0);
    set_class(m, "m px");
    solve(root);
    nuc_motion_tick(300.5);
    assert_eq!(size_of(1).0, 250.0);
    // Back in flight: from where it is, in the time it had used.
    at(300.5);
    set_class(m, "m");
    solve(root);
    assert_eq!(size_of(1).0, 250.0);
    nuc_motion_tick(300.75);
    assert_eq!(size_of(1).0, 275.0);
    nuc_motion_tick(301.0);
    assert_eq!(size_of(1).0, 300.0);
}

#[test]
fn a_mixed_value_in_flight_reverses_and_retargets() {
    setup(MIXED);
    let (root, a) = one("a");
    at(200.0);
    set_class(a, "a pc");
    solve(root);
    nuc_motion_tick(200.4);
    // calc(60px + 20%).
    assert_eq!(size_of(1).0, 120.0);
    // Back at 40 %: 400 ms from there.
    at(200.4);
    set_class(a, "a");
    solve(root);
    assert_eq!(size_of(1).0, 120.0);
    nuc_motion_tick(200.6);
    assert_eq!(size_of(1).0, 110.0);
    nuc_motion_tick(200.8);
    assert_eq!(size_of(1).0, 100.0);
    // A new target in flight: from calc(50px + 25%) to 200px in a whole second.
    at(210.0);
    set_class(a, "a pc");
    solve(root);
    nuc_motion_tick(210.5);
    assert_eq!(size_of(1).0, 125.0);
    at(210.5);
    set_class(a, "a big");
    solve(root);
    assert_eq!(size_of(1).0, 125.0);
    nuc_motion_tick(211.0);
    // calc(125px + 12.5%), 162.5 pt: a whole number of points from 200, 200 − 38.
    assert_eq!(
        size_of(1).0,
        200.0 - (200.0f32 - (125.0 + 0.125 * 300.0)).round()
    );
    nuc_motion_tick(211.5);
    assert_eq!(size_of(1).0, 200.0);
}

#[test]
fn percentages_interpolate_as_percentages() {
    setup(".a { width: 20%; height: 20px; transition: width 1s linear; } .a.w { width: 60%; }");
    let (root, a) = one("a");
    at(200.0);
    set_class(a, "a w");
    solve(root);
    nuc_motion_tick(200.5);
    // 40 % of the 300 pt root.
    assert_eq!(size_of(1), (120.0, 20.0));
}

#[test]
fn without_an_animator_layout_changes_at_once() {
    setup_plain(GROW);
    let (root, a) = one("a");
    set_class(a, "a w");
    solve(root);
    assert_eq!(size_of(1), (300.0, 20.0));
}

#[test]
fn a_layout_and_a_visual_transition_run_side_by_side() {
    setup(
        ".a { width: 100px; height: 20px; opacity: 1; transition: width 1s linear, opacity 1s; } \
         .a.on { width: 200px; opacity: 0.5; }",
    );
    let (root, a) = one("a");
    take();
    at(200.0);
    set_class(a, "a on");
    solve(root);
    let got = take();
    // The opacity goes to the host; the width stays with the engine.
    assert_eq!(transitions(&got, 1).len(), 1);
    assert_eq!(transitions(&got, 1)[0].style, StyleProp::Opacity);
    nuc_motion_tick(200.5);
    assert_eq!(size_of(1), (150.0, 20.0));
    // Losing the transition mid-way: the width jumps, and the host hears of the opacity only.
    at(200.5);
    set_class(a, "b on");
    solve(root);
    assert!(
        take().iter().all(
            |g| !matches!(g, Got::Motion(_, r) if r.contains(&Record::Cancel(StyleProp::Width)))
        )
    );
}

/// A node like [`node`]'s, on a screen of `scale` pixels per pt.
fn node_at(class: &str, owner: usize, scale: f32) -> *mut Node {
    let n = NLCreate(scale);
    unsafe {
        nuc_node_set_element(n, VIEW);
        nuc_node_set_class_name(n, class.as_ptr().cast(), class.len());
        NLSetFrameCallback(n, owner as *mut c_void, Some(on_frame));
    }
    n
}

const PUSH: &str = ".col { display: flex; flex-direction: column; width: 200px; } \
                    .a { height: 20px; transition: height 1s linear; } .a.tall { height: 60.5px; } \
                    .b { height: 10.4px; }";

type Sizes = Vec<(f32, f32)>;

/// A column of a block that grows and three boxes under it, at `scale`; the sizes of the boxes
/// under it at every frame of the transition, and at its end.
fn pushed(scale: f32) -> (Sizes, Sizes) {
    FRAMES.with(|f| f.borrow_mut().clear());
    let root = NLCreate(scale);
    let col = node_at("col", 9, scale);
    let a = node_at("a", 1, scale);
    add(root, &[col]);
    add(col, &[a]);
    for owner in 2..5 {
        add(col, &[node_at("b", owner, scale)]);
    }
    solve(root);
    at(200.0);
    set_class(a, "a tall");
    solve(root);
    let start = FRAMES.with(|f| f.borrow().len());
    for i in 1..10 {
        nuc_motion_tick(200.0 + f64::from(i) * 0.097);
    }
    let in_flight: Sizes = FRAMES.with(|f| {
        f.borrow()[start..]
            .iter()
            .filter(|(o, _, _)| (2..5).contains(o))
            .map(|(_, w, h)| (*w, *h))
            .collect()
    });
    nuc_motion_tick(201.5);
    let end = (2..5).map(size_of).collect();
    (in_flight, end)
}

#[test]
fn what_is_under_a_growing_block_moves_and_keeps_its_size() {
    for scale in [1.0, 2.0, 3.0] {
        setup(PUSH);
        let (in_flight, end) = pushed(scale);
        // The frames are snapped against their absolute position: a block that grew by a
        // fraction of a pixel would give some of the boxes under it another height at every
        // frame. Its height in flight is on the pixel grid, so they only move.
        assert_eq!(
            in_flight.len(),
            27,
            "three boxes moved at each of nine frames"
        );
        let before = [in_flight[0], in_flight[1], in_flight[2]];
        for frame in in_flight.chunks(3) {
            assert_eq!(frame, before, "at scale {scale}");
        }
        // The end is the style's own value, not a rounded one: what a host without an animator
        // gets at once.
        setup_plain(PUSH);
        nuc_set_animator(None, None, None, None);
        let (_, plain) = pushed(scale);
        assert_eq!(end, plain, "at scale {scale}");
    }
}

/// Boxes of a height that is a fraction of a point overlapping by a margin with a percentage (of
/// the column's 200 pt): `.open` moves the card after it down, `.open2` the one after the second.
const OVERLAP: &str = ".col { display: flex; flex-direction: column; width: 200px; } \
                       .k { height: 63.68px; transition: margin-top 1s linear; } \
                       .k + .k { margin-top: calc(10px - 50%); } \
                       .k.open + .k, .k.open2 + .k { margin-top: 7px; }";

/// A column of four cards (owners 1..=4) at `scale`, after `first` is given to the first card's
/// class and laid out.
fn overlapping(scale: f32, first: &str) -> (*mut Node, Vec<*mut Node>) {
    FRAMES.with(|f| f.borrow_mut().clear());
    let root = NLCreate(scale);
    let col = node_at("col", 9, scale);
    add(root, &[col]);
    let cards: Vec<*mut Node> = (1..5)
        .map(|o| node_at(if o == 1 { first } else { "k" }, o, scale))
        .collect();
    add(col, &cards);
    solve(root);
    (root, cards)
}

/// The frames given to `owners` from the `start`th delivery on, in order.
fn frames_since(start: usize, owners: std::ops::RangeInclusive<usize>) -> Sizes {
    FRAMES.with(|f| {
        f.borrow()[start..]
            .iter()
            .filter(|(o, _, _)| owners.contains(o))
            .map(|(_, w, h)| (*w, *h))
            .collect()
    })
}

#[test]
fn what_follows_a_margin_with_a_percentage_in_flight_moves_and_keeps_its_size() {
    for scale in [1.0, 2.0, 3.0] {
        setup(OVERLAP);
        let (root, cards) = overlapping(scale, "k");
        at(200.0);
        set_class(cards[0], "k open");
        solve(root);
        let start = FRAMES.with(|f| f.borrow().len());
        for i in 1..30 {
            nuc_motion_tick(200.0 + f64::from(i) * 0.0331);
        }
        // The second card's margin goes from -90 pt to 7 pt; it and the cards after it only move.
        // Snapped against their absolute positions, a move by a fraction of a step would give a
        // card of 63.68 pt one step more or less here and there: for a host, a resize that draws
        // its paint again. Its margin in flight is a whole number of steps from its end, so the
        // cards keep one size through the frames (it may differ from the size at rest once, at the
        // first frame, where the exact start gives way to the steps).
        let in_flight = frames_since(start, 2..=4);
        assert!(!in_flight.is_empty(), "the cards moved");
        // Each card keeps one size through the frames.
        for owner in 2..5usize {
            let mut own: Vec<f32> = FRAMES.with(|f| {
                f.borrow()[start..]
                    .iter()
                    .filter(|(o, _, _)| *o == owner)
                    .map(|(_, _, h)| *h)
                    .collect()
            });
            own.dedup();
            own.sort_by(f32::total_cmp);
            own.dedup();
            assert!(
                own.len() <= 1,
                "at scale {scale}: card {owner} had the heights {own:?}"
            );
        }
        nuc_motion_tick(201.5);
    }
}

#[test]
fn what_follows_two_margins_moving_the_other_way_at_once_stays() {
    for scale in [1.0, 2.0, 3.0] {
        setup(OVERLAP);
        let (root, cards) = overlapping(scale, "k open");
        at(200.0);
        // The second card's margin goes back to -90 pt as the third card's goes to 7 pt, with the
        // same timing: their sum stays, and so does the fourth card.
        set_class(cards[0], "k");
        set_class(cards[1], "k open2");
        solve(root);
        let start = FRAMES.with(|f| f.borrow().len());
        for i in 1..30 {
            nuc_motion_tick(200.0 + f64::from(i) * 0.0331);
        }
        nuc_motion_tick(201.5);
        assert_eq!(
            frames_since(start, 4..=4),
            [],
            "at scale {scale}: the fourth card was given frames"
        );
    }
}

// ---------------------------------------------------------------------------------------------
// Layout properties in key frames: the engine steps them and lays out at every frame.

const GROWS: &str = "@keyframes grow { from { width: 100px } to { width: 300px } } \
                     @keyframes to-wide { to { width: 300px } } \
                     @keyframes to-half { to { width: 50% } } \
                     .a { width: 50px; height: 20px; animation: grow 1s linear; } \
                     .a.keep { animation-fill-mode: forwards; } \
                     .a.back { animation-fill-mode: backwards; animation-delay: 500ms; } \
                     .a.late { animation-delay: 500ms; } \
                     .a.twice { animation-iteration-count: 2; animation-direction: alternate; } \
                     .a.ever { animation-iteration-count: infinite; } \
                     .a.paused { animation-play-state: paused; } \
                     .a.none { animation: none; } \
                     .b { width: 100px; height: 20px; animation: to-wide 1s linear; } \
                     .c { width: 100px; height: 20px; animation: to-half 1s linear; } \
                     .i { width: 80px !important; height: 20px; animation: grow 1s linear; }";

/// The node of `one(class)`, whose animation starts with its first style at 200 s.
fn animated(class: &str) -> (*mut Node, *mut Node) {
    setup(GROWS);
    scheduled();
    at(200.0);
    one(class)
}

#[test]
fn a_width_in_key_frames_is_laid_out_frame_by_frame() {
    let (root, _) = animated("a");
    // Its first frame, at once: the first key frame's width. The host hears nothing of it.
    assert_eq!(size_of(1), (100.0, 20.0));
    assert!(
        take().iter().all(|g| !matches!(g, Got::Motion(..))),
        "a layout track is the engine's own"
    );
    assert_eq!(scheduled(), [(1, 0.0)], "a tick at every frame");
    nuc_motion_tick(200.25);
    assert_eq!(size_of(1).0, 150.0);
    nuc_motion_tick(200.5);
    assert_eq!(size_of(1).0, 200.0);
    // A solve between frames leaves it where it is.
    at(200.5);
    solve(root);
    assert_eq!(size_of(1).0, 200.0);
    // Over, without a fill: its own width, and the frames stop.
    nuc_motion_tick(201.0);
    assert_eq!(size_of(1).0, 50.0);
    assert_eq!(scheduled(), [(0, 0.0)]);
    FRAMES.with(|f| f.borrow_mut().clear());
    nuc_motion_tick(202.0);
    assert_eq!(frames_delivered(), 0);
}

#[test]
fn a_fill_holds_the_first_or_the_last_key_frame() {
    // Forwards: the last key frame stays, with no frame asked for after it.
    let (root, _) = animated("a keep");
    nuc_motion_tick(201.0);
    assert_eq!(size_of(1).0, 300.0);
    assert_eq!(scheduled().last(), Some(&(0, 0.0)));
    at(205.0);
    solve(root);
    assert_eq!(size_of(1).0, 300.0);
}

#[test]
fn a_delayed_layout_animation_wakes_the_engine_once() {
    // A delay: its own width until then, and one wake when it starts.
    let (_, _) = animated("a late");
    assert_eq!(size_of(1).0, 50.0);
    assert_eq!(scheduled(), [(2, 0.5)]);
    nuc_motion_tick(200.5);
    assert_eq!(size_of(1).0, 100.0);
    assert_eq!(scheduled(), [(1, 0.0)]);
    nuc_motion_tick(201.0);
    assert_eq!(size_of(1).0, 200.0);
}

#[test]
fn a_backwards_fill_shows_the_first_key_frame_in_the_delay() {
    let (_, _) = animated("a back");
    assert_eq!(size_of(1).0, 100.0);
    nuc_motion_tick(201.0);
    assert_eq!(size_of(1).0, 200.0);
}

#[test]
fn iterations_directions_and_the_play_state() {
    // Twice, alternating: there and back.
    let (root, a) = animated("a twice");
    nuc_motion_tick(200.75);
    assert_eq!(size_of(1).0, 250.0);
    nuc_motion_tick(201.25);
    assert_eq!(size_of(1).0, 250.0);
    nuc_motion_tick(201.75);
    assert_eq!(size_of(1).0, 150.0);
    nuc_motion_tick(202.0);
    assert_eq!(size_of(1).0, 50.0);
    assert_eq!(scheduled().last(), Some(&(0, 0.0)));
    let _ = (root, a);
}

#[test]
fn an_infinite_animation_pauses_resumes_and_leaves() {
    // Infinite: the frames never stop by themselves.
    let (root2, b) = animated("a ever");
    nuc_motion_tick(207.25);
    assert_eq!(size_of(1).0, 150.0);
    assert_eq!(scheduled(), [(1, 0.0)]);
    // Paused: it stays where it is and no frame is asked for; resumed, it goes on from there.
    at(207.25);
    set_class(b, "a ever paused");
    solve(root2);
    assert_eq!(size_of(1).0, 150.0);
    assert_eq!(scheduled(), [(0, 0.0)]);
    at(300.0);
    solve(root2);
    assert_eq!(size_of(1).0, 150.0);
    set_class(b, "a ever");
    solve(root2);
    assert_eq!(scheduled(), [(1, 0.0)]);
    nuc_motion_tick(300.25);
    assert_eq!(size_of(1).0, 200.0);
    // Its name leaves: its own width at once, and no more frames.
    at(300.25);
    set_class(b, "a none");
    solve(root2);
    assert_eq!(size_of(1).0, 50.0);
    assert_eq!(scheduled(), [(0, 0.0)]);
}

#[test]
fn a_key_frame_without_a_value_is_the_nodes_own() {
    // `to { width: 300px }` alone: from its own 100.
    let (_, _) = animated("b");
    assert_eq!(size_of(1).0, 100.0);
    nuc_motion_tick(200.5);
    assert_eq!(size_of(1).0, 200.0);
}

#[test]
fn a_percentage_key_frame_against_a_length() {
    // calc(50px + 25%) of the 300 pt root half way.
    let (_, _) = animated("c");
    nuc_motion_tick(200.5);
    assert_eq!(size_of(1).0, 125.0);
}

#[test]
fn an_important_declaration_beats_an_animation() {
    let (_, _) = animated("i");
    assert_eq!(size_of(1).0, 80.0);
    nuc_motion_tick(200.5);
    assert_eq!(size_of(1).0, 80.0);
}

#[test]
fn values_that_dont_interpolate_switch_at_the_middle() {
    setup(
        "@keyframes open { from { width: 100px } to { width: auto } } \
         .a { width: 50px; height: 20px; animation: open 1s linear forwards; }",
    );
    scheduled();
    at(200.0);
    let (root, _) = one("a");
    // 100px to `auto`: no value between them. The length until the middle, then `auto` (the
    // 300 pt of its container), which its cascade takes as a declaration.
    assert_eq!(size_of(1).0, 100.0);
    nuc_motion_tick(200.25);
    assert_eq!(size_of(1).0, 100.0);
    nuc_motion_tick(200.5);
    assert_eq!(size_of(1).0, 300.0);
    nuc_motion_tick(201.0);
    assert_eq!(size_of(1).0, 300.0);
    at(203.0);
    solve(root);
    assert_eq!(size_of(1).0, 300.0, "the fill keeps `auto`");
}

#[test]
fn a_keyword_longhand_in_key_frames_switches_at_the_middle() {
    setup(
        "@keyframes turn { from { flex-direction: row } to { flex-direction: column } } \
         .r { display: flex; width: 200px; animation: turn 1s linear; } \
         .k { width: 10px; height: 10px; }",
    );
    // A row until the middle, then a column, then its own row again.
    let root = NLCreate(1.0);
    let row = node("r", 5);
    let (k1, k2) = (node("k", 6), node("k", 7));
    add(root, &[row]);
    add(row, &[k1, k2]);
    at(300.0);
    solve(root);
    assert_eq!(size_of(5), (200.0, 10.0));
    nuc_motion_tick(300.25);
    assert_eq!(size_of(5), (200.0, 10.0));
    nuc_motion_tick(300.75);
    assert_eq!(size_of(5), (200.0, 20.0));
    nuc_motion_tick(301.0);
    assert_eq!(size_of(5), (200.0, 10.0));
}

#[test]
fn an_animation_shows_over_a_transition_of_the_same_property() {
    setup(
        "@keyframes grow { from { width: 100px } to { width: 300px } } \
         .a { width: 50px; height: 20px; transition: width 4s linear; } \
         .a.w { width: 250px; } .a.go { animation: grow 1s linear; }",
    );
    let (root, a) = one("a");
    at(200.0);
    set_class(a, "a w");
    solve(root);
    nuc_motion_tick(201.0);
    assert_eq!(size_of(1).0, 100.0);
    // The animation starts while the transition runs: its key frames show.
    at(201.0);
    set_class(a, "a w go");
    solve(root);
    assert_eq!(size_of(1).0, 100.0);
    nuc_motion_tick(201.5);
    assert_eq!(size_of(1).0, 200.0);
    // Over: the transition, which went on under it.
    nuc_motion_tick(202.0);
    assert_eq!(size_of(1).0, 150.0);
    nuc_motion_tick(204.0);
    assert_eq!(size_of(1).0, 250.0);
}

#[test]
fn only_what_a_layout_animation_moves_is_delivered() {
    setup(
        "@keyframes tall { from { height: 20px } to { height: 120px } } \
         .col { display: flex; flex-direction: column; width: 200px; } \
         .a { height: 20px; } .a.go { animation: tall 1s linear; } \
         .b { height: 10px; } .side { width: 50px; height: 50px; }",
    );
    let root = NLCreate(1.0);
    let col = node("col", 9);
    let a = node("a", 1);
    let after = node("b", 2);
    let side = node("side", 3);
    let inside = node("b", 4);
    add(root, &[col, side]);
    add(col, &[a, after]);
    add(side, &[inside]);
    solve(root);
    at(200.0);
    set_class(a, "a go");
    solve(root);
    FRAMES.with(|f| f.borrow_mut().clear());
    nuc_motion_tick(200.5);
    assert_eq!(size_of(1), (200.0, 70.0));
    let delivered: Vec<usize> = FRAMES.with(|f| f.borrow().iter().map(|(o, _, _)| *o).collect());
    assert!(delivered.contains(&1) && delivered.contains(&9) && delivered.contains(&2));
    assert!(!delivered.contains(&4), "{delivered:?}");
}

// ---------------------------------------------------------------------------------------------
// Layout properties in `@starting-style`.

const ENTERS: &str = ".r { height: 40px; width: 50%; opacity: 1; \
                           transition: height 1s linear, width 1s linear, opacity 1s linear; } \
                      .r.gone { display: none; } \
                      @starting-style { .r { height: 0; width: 20px; opacity: 0; } } \
                      .v { height: 40px; opacity: 1; transition: height 1s linear, opacity 1s linear; } \
                      @starting-style { .v { opacity: 0; } }";

#[test]
fn a_new_node_grows_from_its_starting_style() {
    setup(ENTERS);
    scheduled();
    at(200.0);
    let (root, r) = one("r");
    // Its first frame is its starting style's: 20 pt wide and no height.
    assert_eq!(size_of(1), (20.0, 0.0));
    assert_eq!(scheduled(), [(1, 0.0)], "a tick at every frame");
    // The opacity goes to the host with its start value; the layout stays with the engine.
    let got = take();
    let started = transitions(&got, 1);
    assert_eq!(started.len(), 1);
    assert_eq!(started[0].style, StyleProp::Opacity);
    assert_eq!(started[0].from, Some(num(0.0)));
    nuc_motion_tick(200.5);
    // The width between 20px and 50% of the 300 pt root: calc(10px + 25%).
    assert_eq!(size_of(1), (85.0, 20.0));
    nuc_motion_tick(201.0);
    assert_eq!(size_of(1), (150.0, 40.0));
    assert_eq!(scheduled(), [(0, 0.0)]);
    // Hidden and shown again: it enters again.
    at(210.0);
    set_class(r, "r gone");
    solve(root);
    set_class(r, "r");
    solve(root);
    assert_eq!(size_of(1), (20.0, 0.0));
    nuc_motion_tick(210.25);
    assert_eq!(size_of(1).1, 10.0);
    nuc_motion_tick(211.0);
    assert_eq!(size_of(1), (150.0, 40.0));
}

#[test]
fn a_starting_style_without_layout_properties_starts_no_layout_transition() {
    setup(ENTERS);
    scheduled();
    at(200.0);
    let (_, _) = one("v");
    assert_eq!(size_of(1).1, 40.0);
    assert!(scheduled().is_empty(), "no frames were asked for");
}

#[test]
fn a_class_change_of_an_entered_node_doesnt_start_from_the_starting_style() {
    setup(ENTERS);
    at(200.0);
    let (root, r) = one("r");
    nuc_motion_tick(201.5);
    assert_eq!(size_of(1), (150.0, 40.0));
    // Restyled with nothing changed: nothing moves.
    scheduled();
    at(205.0);
    set_class(r, "r other");
    solve(root);
    assert_eq!(size_of(1), (150.0, 40.0));
    assert!(scheduled().is_empty());
}

// ---------------------------------------------------------------------------------------------
// Text metrics (`font-size`, `line-height`, `letter-spacing`): stepped through the cascade.

unsafe extern "C" fn one_line(_: *mut c_void, _: f32, _: c_int, _: f32, _: c_int) -> NLSize {
    NLSize {
        width: 50.0,
        height: 20.0,
    }
}

/// A text leaf (the package's `Text`).
fn label(class: &str, owner: usize) -> *mut Node {
    const TEXT: u16 = 2;
    let n = NLCreate(1.0);
    unsafe {
        nuc_node_set_element(n, TEXT);
        nuc_node_set_class_name(n, class.as_ptr().cast(), class.len());
        NLSetFrameCallback(n, owner as *mut c_void, Some(on_frame));
        NLSetMeasureCallback(n, std::ptr::null_mut(), Some(one_line));
    }
    n
}

/// The last value of `prop` a view was painted with.
fn last_painted(owner: usize, prop: StyleProp) -> Option<StyleValue> {
    GOT.with(|g| {
        g.borrow().iter().rev().find_map(|g| match g {
            Got::Paint(o, list) if *o == owner => list
                .iter()
                .find(|(p, _)| *p == prop)
                .map(|(_, v)| v.clone()),
            _ => None,
        })
    })
}

fn host_heard_no_motion() -> bool {
    GOT.with(|g| g.borrow().iter().all(|g| !matches!(g, Got::Motion(..))))
}

const SIZES: &str = ".t { font-size: 10px; line-height: 1; letter-spacing: 0px; \
                          transition: font-size 1s linear, line-height 1s linear, letter-spacing 1s linear; } \
                     .t.big { font-size: 20px; line-height: 2; letter-spacing: 4px; } \
                     .box { font-size: 10px; padding-left: 1em; transition: font-size 1s linear; } \
                     .box.big { font-size: 20px; } \
                     .k { width: 2em; height: 1em; } .in { } \
                     .n { line-height: normal; transition: line-height 1s linear; } \
                     .n.l { line-height: 20px; }";

#[test]
fn a_texts_font_size_transitions_frame_by_frame() {
    setup(SIZES);
    let root = NLCreate(1.0);
    let t = label("t", 1);
    add(root, &[t]);
    solve(root);
    assert_eq!(last_painted(1, StyleProp::FontSize), Some(num(10.0)));
    take();
    scheduled();
    at(200.0);
    set_class(t, "t big");
    solve(root);
    // Nothing for the animator: the engine steps it. The text keeps its size until the first
    // frame, and a tick at every frame is asked for.
    assert!(host_heard_no_motion());
    assert!(matches!(
        last_painted(1, StyleProp::FontSize),
        None | Some(StyleValue::Number(10.0))
    ));
    assert_eq!(scheduled(), [(1, 0.0)]);
    nuc_motion_tick(200.25);
    assert_eq!(last_painted(1, StyleProp::FontSize), Some(num(12.5)));
    assert_eq!(
        last_painted(1, StyleProp::LineHeight),
        Some(StyleValue::Em(1.25))
    );
    assert_eq!(last_painted(1, StyleProp::LetterSpacing), Some(num(1.0)));
    nuc_motion_tick(200.5);
    assert_eq!(last_painted(1, StyleProp::FontSize), Some(num(15.0)));
    // Back at half: 500 ms from there.
    at(200.5);
    set_class(t, "t");
    solve(root);
    assert_eq!(last_painted(1, StyleProp::FontSize), Some(num(15.0)));
    nuc_motion_tick(200.75);
    assert_eq!(last_painted(1, StyleProp::FontSize), Some(num(12.5)));
    nuc_motion_tick(201.0);
    assert_eq!(last_painted(1, StyleProp::FontSize), Some(num(10.0)));
    assert_eq!(
        scheduled(),
        [(0, 0.0)],
        "the frames stop with the transition"
    );
    assert!(host_heard_no_motion());
}

#[test]
fn a_containers_font_size_moves_its_texts_and_its_em_lengths() {
    setup(SIZES);
    let root = NLCreate(1.0);
    let boxed = node("box", 1);
    let t = label("in", 2);
    let k = node("k", 3);
    add(root, &[boxed]);
    add(boxed, &[t, k]);
    solve(root);
    assert_eq!(size_of(3), (20.0, 10.0));
    at(200.0);
    set_class(boxed, "box big");
    solve(root);
    // Nothing moved yet.
    assert_eq!(size_of(3), (20.0, 10.0));
    nuc_motion_tick(200.5);
    // The text under it is painted at the size in flight, the child's `em` lengths follow.
    assert_eq!(last_painted(2, StyleProp::FontSize), Some(num(15.0)));
    assert_eq!(size_of(3), (30.0, 15.0));
    nuc_motion_tick(201.0);
    assert_eq!(last_painted(2, StyleProp::FontSize), Some(num(20.0)));
    assert_eq!(size_of(3), (40.0, 20.0));
    // The container's own `padding-left: 1em` followed: the child is 20 pt in.
    let x = unsafe { NLGetFrame(k) }.x;
    assert_eq!(x, 20.0);
    assert!(host_heard_no_motion());
}

#[test]
fn normal_has_nothing_between_it_and_a_length() {
    setup(SIZES);
    let root = NLCreate(1.0);
    let t = label("n", 1);
    add(root, &[t]);
    solve(root);
    scheduled();
    at(200.0);
    set_class(t, "n l");
    solve(root);
    assert_eq!(last_painted(1, StyleProp::LineHeight), Some(num(20.0)));
    assert!(scheduled().is_empty(), "no frames were asked for");
}

#[test]
fn a_font_size_in_key_frames() {
    setup(
        "@keyframes swell { from { font-size: 10px; line-height: 1; letter-spacing: 0px } \
                            to { font-size: 30px; line-height: 2; letter-spacing: 2px } } \
         .t { font-size: 12px; animation: swell 1s linear; } .t.none { animation: none; }",
    );
    scheduled();
    at(200.0);
    let root = NLCreate(1.0);
    let t = label("t", 1);
    add(root, &[t]);
    solve(root);
    // Its first frame is the first key frame; the host gets no track of it.
    assert_eq!(last_painted(1, StyleProp::FontSize), Some(num(10.0)));
    assert!(host_heard_no_motion());
    assert_eq!(scheduled(), [(1, 0.0)]);
    nuc_motion_tick(200.5);
    assert_eq!(last_painted(1, StyleProp::FontSize), Some(num(20.0)));
    assert_eq!(
        last_painted(1, StyleProp::LineHeight),
        Some(StyleValue::Em(1.5))
    );
    assert_eq!(last_painted(1, StyleProp::LetterSpacing), Some(num(1.0)));
    // Over, without a fill: its own size.
    nuc_motion_tick(201.0);
    assert_eq!(last_painted(1, StyleProp::FontSize), Some(num(12.0)));
    assert_eq!(scheduled(), [(0, 0.0)]);
}

#[test]
fn a_node_without_metric_motion_keeps_its_cascade_shared() {
    // A transition of something else, and no key frame of a metric: a font size changes at
    // once, as it did.
    setup(
        ".t { font-size: 10px; opacity: 1; transition: opacity 1s; } .t.big { font-size: 20px; }",
    );
    let root = NLCreate(1.0);
    let t = label("t", 1);
    add(root, &[t]);
    solve(root);
    scheduled();
    at(200.0);
    set_class(t, "t big");
    solve(root);
    assert_eq!(last_painted(1, StyleProp::FontSize), Some(num(20.0)));
    assert!(scheduled().is_empty());
}

// ---------------------------------------------------------------------------------------------
// `animation-composition`: a key frame's value over the node's own.

const COMPOSED: &str = "@keyframes lift { to { translate: 0 -10px; opacity: 0.5 } } \
                        @keyframes wider { to { width: 40px } } \
                        .a { translate: 30px 0; opacity: 0.25; width: 100px; height: 20px; } \
                        .a.add { animation: lift 1s linear; animation-composition: add; } \
                        .a.acc { animation: lift 1s linear; animation-composition: accumulate; } \
                        .a.plain { animation: lift 1s linear; } \
                        .a.far { translate: 80px 0; } \
                        .a.grow { animation: wider 1s linear; animation-composition: add; }";

/// The key frames of the one track of `style` of the animations a view was last sent.
fn frames_of(got: &[Got], owner: usize, style: StyleProp) -> Vec<Option<StyleValue>> {
    let lists = animations(got, owner);
    let list = lists.last().expect("an animations record");
    let track = list[0]
        .tracks
        .iter()
        .find(|t| t.style == style)
        .expect("a track of the style");
    track.frames.iter().map(|f| f.value.clone()).collect()
}

fn translate(x: f32, y: f32) -> StyleValue {
    StyleValue::Transform3(std::sync::Arc::from([
        css_paint::value::Transform3Fn::Translate(x, y, 0.0),
    ]))
}

#[test]
fn an_added_key_frame_goes_out_over_the_nodes_own_value() {
    setup(COMPOSED);
    let (root, a) = one("a");
    take();
    at(200.0);
    set_class(a, "a plain");
    solve(root);
    let got = take();
    // `replace`: the key frame's own values; the implicit `from` is the view's.
    assert_eq!(
        frames_of(&got, 1, StyleProp::Translate),
        [None, Some(translate(0.0, -10.0))]
    );
    assert_eq!(
        frames_of(&got, 1, StyleProp::Opacity),
        [None, Some(num(0.5))]
    );
    // `add`: over the node's `translate: 30px 0` and `opacity: 0.25`.
    set_class(a, "a add");
    solve(root);
    let got = take();
    assert_eq!(
        frames_of(&got, 1, StyleProp::Translate),
        [None, Some(translate(30.0, -10.0))]
    );
    assert_eq!(
        frames_of(&got, 1, StyleProp::Opacity),
        [None, Some(num(0.75))]
    );
    // The value under it changes: the key frames follow, the run goes on.
    let id = animations(&got, 1).last().unwrap()[0].id;
    set_class(a, "a add far");
    solve(root);
    let got = take();
    assert_eq!(
        frames_of(&got, 1, StyleProp::Translate),
        [None, Some(translate(80.0, -10.0))]
    );
    assert_eq!(animations(&got, 1).last().unwrap()[0].id, id);
    // `accumulate` of numbers and of one translation is the same sum.
    set_class(a, "a acc");
    solve(root);
    let got = take();
    assert_eq!(
        frames_of(&got, 1, StyleProp::Translate),
        [None, Some(translate(30.0, -10.0))]
    );
}

#[test]
fn an_added_layout_key_frame_is_over_the_nodes_own_length() {
    setup(COMPOSED);
    let (root, a) = one("a");
    at(200.0);
    set_class(a, "a grow");
    solve(root);
    // `to { width: 40px }` added to its own 100: from 100 to 140.
    assert_eq!(size_of(1).0, 100.0);
    nuc_motion_tick(200.5);
    assert_eq!(size_of(1).0, 120.0);
    nuc_motion_tick(200.75);
    assert_eq!(size_of(1).0, 130.0);
}

// ---------------------------------------------------------------------------------------------
// Events.

fn events() -> Vec<(u8, String, f64)> {
    EVENTS.with(|e| {
        std::mem::take(&mut *e.borrow_mut())
            .into_iter()
            .map(|(_, kind, name, elapsed)| (kind, name, (elapsed * 1000.0).round() / 1000.0))
            .collect()
    })
}

const RUN: u8 = 1;
const START: u8 = 2;
const END: u8 = 4;
const CANCEL: u8 = 8;
const A_START: u8 = 16;
const A_ITERATION: u8 = 32;
const A_END: u8 = 64;
const A_CANCEL: u8 = 128;

#[test]
fn a_transition_reports_run_start_and_end_by_the_engines_clock() {
    setup(".a { opacity: 1; transition: opacity 400ms linear 100ms; } .a.on { opacity: 0; }");
    let (root, a) = one("a");
    unsafe { nuc_node_set_motion_events(a, 15) };
    scheduled();
    at(300.0);
    set_class(a, "a on");
    solve(root);
    // Nothing is sent from inside the layout: the engine asks for a tick at once.
    assert!(events().is_empty());
    assert_eq!(scheduled(), [(2, 0.0)]);
    nuc_motion_tick(300.0);
    assert_eq!(events(), [(RUN, "opacity".to_owned(), 0.0)]);
    let next = scheduled();
    assert!(
        next.len() == 1 && (next[0].1 - 0.1).abs() < 1e-9,
        "{next:?}"
    );
    nuc_motion_tick(300.1);
    assert_eq!(events(), [(START, "opacity".to_owned(), 0.0)]);
    scheduled();
    nuc_motion_tick(300.5);
    assert_eq!(events(), [(END, "opacity".to_owned(), 0.4)]);
    assert!(scheduled().is_empty(), "nothing more to wake for");
}

#[test]
fn a_replaced_transition_is_cancelled_first() {
    setup(".a { opacity: 1; transition: opacity 1s linear; } .a.on { opacity: 0; }");
    let (root, a) = one("a");
    unsafe { nuc_node_set_motion_events(a, 15) };
    at(300.0);
    set_class(a, "a on");
    solve(root);
    nuc_motion_tick(300.0);
    events();
    at(300.25);
    set_class(a, "a");
    solve(root);
    nuc_motion_tick(300.25);
    assert_eq!(
        events(),
        [
            (CANCEL, "opacity".to_owned(), 0.25),
            (RUN, "opacity".to_owned(), 0.0),
            (START, "opacity".to_owned(), 0.0)
        ]
    );
    // The reversal takes the 250 ms it had used; the first one's end never comes.
    nuc_motion_tick(300.5);
    assert_eq!(events(), [(END, "opacity".to_owned(), 0.25)]);
    nuc_motion_tick(302.0);
    assert!(events().is_empty());
}

#[test]
fn only_the_events_a_node_listens_to_are_sent_and_none_costs_nothing() {
    setup(".a { opacity: 1; transition: opacity 200ms linear; } .a.on { opacity: 0; }");
    let (root, a) = one("a");
    scheduled();
    // Nobody listens: no wake is asked for.
    at(300.0);
    set_class(a, "a on");
    solve(root);
    assert!(scheduled().is_empty());
    // Only `transitionend`.
    unsafe { nuc_node_set_motion_events(a, END) };
    at(301.0);
    set_class(a, "a");
    solve(root);
    nuc_motion_tick(301.0);
    assert!(events().is_empty());
    nuc_motion_tick(301.2);
    assert_eq!(events(), [(END, "opacity".to_owned(), 0.2)]);
}

#[test]
fn a_layout_transition_reports_too() {
    setup(GROW);
    let (root, a) = one("a");
    unsafe { nuc_node_set_motion_events(a, END) };
    at(300.0);
    set_class(a, "a w");
    solve(root);
    nuc_motion_tick(300.5);
    assert!(events().is_empty());
    nuc_motion_tick(301.0);
    assert_eq!(events(), [(END, "width".to_owned(), 1.0)]);
}

#[test]
fn an_animation_reports_start_iterations_and_end() {
    setup(
        "@keyframes k { to { opacity: 0 } } \
         .a { opacity: 1; } .a.go { animation: k 1s linear 500ms 3; }",
    );
    let (root, a) = one("a");
    unsafe { nuc_node_set_motion_events(a, 240) };
    at(300.0);
    set_class(a, "a go");
    solve(root);
    nuc_motion_tick(300.0);
    assert!(events().is_empty(), "its delay isn't over");
    nuc_motion_tick(300.5);
    assert_eq!(events(), [(A_START, "k".to_owned(), 0.0)]);
    nuc_motion_tick(301.5);
    assert_eq!(events(), [(A_ITERATION, "k".to_owned(), 1.0)]);
    nuc_motion_tick(302.5);
    assert_eq!(events(), [(A_ITERATION, "k".to_owned(), 2.0)]);
    nuc_motion_tick(303.5);
    assert_eq!(events(), [(A_END, "k".to_owned(), 3.0)]);
    nuc_motion_tick(310.0);
    assert!(events().is_empty());
    // Removing the name after its end cancels nothing.
    at(311.0);
    set_class(a, "a");
    solve(root);
    nuc_motion_tick(311.0);
    assert!(events().is_empty());
}

#[test]
fn an_animation_whose_name_leaves_is_cancelled() {
    setup(
        "@keyframes k { to { opacity: 0 } } \
         .a { opacity: 1; } .a.go { animation: k 2s linear infinite; }",
    );
    let (root, a) = one("a");
    unsafe { nuc_node_set_motion_events(a, 240) };
    at(300.0);
    set_class(a, "a go");
    solve(root);
    nuc_motion_tick(300.0);
    assert_eq!(events(), [(A_START, "k".to_owned(), 0.0)]);
    nuc_motion_tick(302.0);
    assert_eq!(events(), [(A_ITERATION, "k".to_owned(), 2.0)]);
    at(302.5);
    set_class(a, "a");
    solve(root);
    nuc_motion_tick(302.5);
    assert_eq!(events(), [(A_CANCEL, "k".to_owned(), 2.5)]);
    nuc_motion_tick(304.0);
    assert!(events().is_empty());
}

// ---------------------------------------------------------------------------------------------
// An animator addressed by node (`nuc_set_node_animator`), as on Android, where the host finds
// the view from the node and may not have it yet.

thread_local! {
    /// What the node hooks received, in order, by node address.
    static NODE_GOT: RefCell<Vec<Got>> = const { RefCell::new(Vec::new()) };
    /// Nodes the host has no view for.
    static VIEWLESS: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
}

fn viewless(n: *mut Node) -> bool {
    VIEWLESS.with(|v| v.borrow().contains(&(n as usize)))
}

unsafe extern "C" fn paint_node(n: *mut Node, bytes: *const u8, len: usize) -> bool {
    if viewless(n) {
        return false;
    }
    let records = css_paint::decode(unsafe { std::slice::from_raw_parts(bytes, len) }).unwrap();
    NODE_GOT.with(|g| g.borrow_mut().push(Got::Paint(n as usize, records)));
    true
}

unsafe extern "C" fn resized_node(_: *mut Node) {}

unsafe extern "C" fn text_changed_node(_: *mut Node) {}

unsafe extern "C" fn motion_node(n: *mut Node, bytes: *const u8, len: usize) -> bool {
    if viewless(n) {
        return false;
    }
    let records =
        css_motion::wire::decode(unsafe { std::slice::from_raw_parts(bytes, len) }).unwrap();
    NODE_GOT.with(|g| g.borrow_mut().push(Got::Motion(n as usize, records)));
    true
}

fn take_node() -> Vec<Got> {
    NODE_GOT.with(|g| std::mem::take(&mut *g.borrow_mut()))
}

fn setup_by_node(css: &str) {
    nuc_set_node_painter(Some(paint_node), Some(resized_node), Some(text_changed_node));
    nuc_set_node_animator(Some(now), Some(motion_node), Some(schedule), Some(event));
    load(css);
}

#[test]
fn a_node_animator_gets_a_transition_before_its_paint() {
    setup_by_node(FADE);
    let (root, a) = one("a");
    assert_eq!(
        take_node(),
        [Got::Paint(a as usize, vec![(StyleProp::Opacity, num(1.0))])]
    );
    set_class(a, "a on");
    solve(root);
    let got = take_node();
    assert_eq!(got.len(), 2, "{got:?}");
    assert!(matches!(&got[0], Got::Motion(n, r) if *n == a as usize
        && matches!(r.as_slice(), [Record::Transition(t)] if t.style == StyleProp::Opacity)));
    assert_eq!(
        got[1],
        Got::Paint(a as usize, vec![(StyleProp::Opacity, num(0.25))])
    );
    assert!(take().is_empty(), "the owner hooks were replaced");
}

#[test]
fn a_node_animator_without_the_view_keeps_the_records_with_their_paint() {
    setup_by_node(FADE);
    let (root, a) = one("a");
    take_node();
    // The view is gone from the host's index when the change comes.
    VIEWLESS.with(|v| v.borrow_mut().push(a as usize));
    at(200.0);
    set_class(a, "a on");
    solve(root);
    assert!(take_node().is_empty());
    // Another solve while it is still missing: nothing is lost, nothing is sent.
    solve(root);
    assert!(take_node().is_empty());
    // The view turns up: the next solve hands over the transition, then its paint, once.
    VIEWLESS.with(|v| v.borrow_mut().clear());
    solve(root);
    let got = take_node();
    assert_eq!(got.len(), 2, "{got:?}");
    assert!(matches!(&got[0], Got::Motion(n, r) if *n == a as usize
        && matches!(r.as_slice(), [Record::Transition(t)] if t.style == StyleProp::Opacity)));
    assert_eq!(
        got[1],
        Got::Paint(a as usize, vec![(StyleProp::Opacity, num(0.25))])
    );
    solve(root);
    assert!(take_node().is_empty());
}

#[test]
fn a_node_animator_without_the_view_keeps_its_animations() {
    setup_by_node(
        "@keyframes k { to { opacity: 0 } } \
         .a { opacity: 1; } .a.go { animation: k 2s linear infinite; }",
    );
    let (root, a) = one("a");
    take_node();
    VIEWLESS.with(|v| v.borrow_mut().push(a as usize));
    at(300.0);
    set_class(a, "a go");
    solve(root);
    assert!(take_node().is_empty());
    // Found half a second later: the list says how far the animation is.
    VIEWLESS.with(|v| v.borrow_mut().clear());
    at(300.5);
    solve(root);
    let got = take_node();
    let list = got.iter().find_map(|g| match g {
        Got::Motion(_, records) => records.iter().find_map(|r| match r {
            Record::Animations(list) => Some(list.clone()),
            _ => None,
        }),
        Got::Paint(..) => None,
    });
    let list = list.unwrap_or_else(|| panic!("no animations in {got:?}"));
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].name, "k");
    assert!((list[0].elapsed - 500.0).abs() < 1.0, "{}", list[0].elapsed);
}

#[test]
fn a_transition_that_waited_for_its_view_has_that_much_less_left() {
    // 200 ms after a delay of 50 ms.
    setup_by_node(FADE);
    let (root, a) = one("a");
    take_node();
    VIEWLESS.with(|v| v.borrow_mut().push(a as usize));
    at(200.0);
    set_class(a, "a on");
    solve(root);
    // Still missing 30 ms later, found after 120 ms: the transition is 70 ms in.
    at(200.03);
    solve(root);
    assert!(take_node().is_empty());
    VIEWLESS.with(|v| v.borrow_mut().clear());
    at(200.12);
    solve(root);
    let got = take_node();
    let t = got
        .iter()
        .find_map(|g| match g {
            Got::Motion(_, records) => records.iter().find_map(|r| match r {
                Record::Transition(t) => Some(t.clone()),
                _ => None,
            }),
            Got::Paint(..) => None,
        })
        .unwrap_or_else(|| panic!("no transition in {got:?}"));
    assert_eq!(t.duration, 200.0);
    assert!((t.delay - (50.0 - 120.0)).abs() < 0.01, "{}", t.delay);
}

// ---------------------------------------------------------------------------------------------
// `interpolate-size` and `calc-size()` (CSS Values 5).

const OPEN: &str = ".g { interpolate-size: allow-keywords; transition: height 1s linear; height: 0; overflow: hidden; } \
                    .g.open { height: auto; } .c { height: 100px; } .c.big { height: 200px; } \
                    .k { transition: height 1s linear; height: 0; overflow: hidden; } .k.open { height: auto; }";

/// A box, owner 1, holding a child of 100 pt, owner 2.
fn opening(class: &str) -> (*mut Node, *mut Node, *mut Node) {
    let root = NLCreate(1.0);
    let g = node(class, 1);
    let c = node("c", 2);
    add(root, &[g]);
    add(g, &[c]);
    solve(root);
    (root, g, c)
}

/// With `interpolate-size: allow-keywords` a height transitions from a length to `auto`: the
/// size `auto` gives, measured at every frame (Chrome 158: 49.98 px at 500 ms of 1 s from 0 to a
/// 100 px content).
#[test]
fn a_height_transitions_to_auto_with_allow_keywords() {
    setup(OPEN);
    let (root, g, c) = opening("g");
    assert_eq!(size_of(1).1, 0.0);
    at(300.0);
    set_class(g, "g open");
    solve(root);
    assert_eq!(size_of(1).1, 0.0);
    nuc_motion_tick(300.5);
    assert_eq!(size_of(1).1, 50.0);
    // The content grows in flight: the end it moves to is the new `auto`.
    set_class(c, "c big");
    solve(root);
    nuc_motion_tick(300.75);
    assert_eq!(size_of(1).1, 150.0);
    nuc_motion_tick(301.0);
    assert_eq!(size_of(1).1, 200.0);
    // Back to 0 from `auto`.
    at(302.0);
    set_class(g, "g");
    solve(root);
    nuc_motion_tick(302.5);
    assert_eq!(size_of(1).1, 100.0);
    nuc_motion_tick(303.0);
    assert_eq!(size_of(1).1, 0.0);
}

/// Without it (`numeric-only`, the initial value) `auto` doesn't interpolate: the height jumps,
/// as in CSS.
#[test]
fn without_allow_keywords_auto_jumps() {
    setup(OPEN);
    let (root, g, _) = opening("k");
    at(300.0);
    set_class(g, "k open");
    solve(root);
    assert_eq!(size_of(1).1, 100.0);
}

/// `calc-size()` as written: the basis's size in an expression. In block flow, as Chrome's check
/// (conformance/css/paint-chrome.ts `calc-size/static`): as a flex item `.h` would be floored by
/// its automatic minimum (its content, 100: `sizing/calc-size-flex-item-automatic-minimum`).
#[test]
fn calc_size_of_auto_and_fit_content() {
    setup(
        ".s { height: calc-size(auto, size + 10px); } .c { height: 100px; width: 30px; } \
         .w { width: calc-size(fit-content, size * 2 + 4px); height: 10px; } \
         .h { height: calc-size(calc-size(auto, size / 2), size + 1px); } .block { display: block; }",
    );
    let root = NLCreate(1.0);
    let doc = document(root);
    let s = node("s", 1);
    let w = node("w", 3);
    let h = node("h", 5);
    let (c1, c2, c3) = (node("c", 2), node("c", 4), node("c", 6));
    add(doc, &[s, w, h]);
    add(s, &[c1]);
    add(w, &[c2]);
    add(h, &[c3]);
    solve(root);
    assert_eq!(size_of(1).1, 110.0);
    assert_eq!(size_of(3).0, 64.0);
    assert_eq!(size_of(5).1, 51.0);
}

/// Key frames with `allow-keywords`: `from { height: 0 }` to the node's own `auto`.
#[test]
fn key_frames_from_a_length_to_auto() {
    setup(
        "@keyframes open { from { height: 0; } } \
         .g { interpolate-size: allow-keywords; overflow: hidden; } .g.run { animation: open 1s linear; } \
         .c { height: 100px; }",
    );
    let (root, g, _) = opening("g");
    at(400.0);
    set_class(g, "g run");
    solve(root);
    nuc_motion_tick(400.5);
    assert_eq!(size_of(1).1, 50.0);
}

// `interpolate-size` inside a parent whose height is `auto`.

const WRAPPED: &str = ".g { interpolate-size: allow-keywords; transition: height 1s linear; height: 0; overflow: hidden; } \
                       .g.open { height: auto; } .c { height: 100px; } \
                       .block { display: block; } .flex { display: flex; flex-direction: column; } \
                       .row { display: flex; align-items: flex-start; }";

/// A block child of the root: the root is a flex column of a definite height, so this box's
/// height is definite after flexing (CSS Flexbox §9.8), and what is inside it lays out as in a
/// browser's document.
fn document(root: *mut Node) -> *mut Node {
    let doc = node("block", 99);
    add(root, &[doc]);
    doc
}

/// A box, owner 1, holding a child of 100 pt, inside `wrappers` (the outermost first, owners
/// 10, 11…) in the [`document`]. No wrapper has a height of its own.
fn opening_in(wrappers: &[&str], class: &str) -> (*mut Node, *mut Node) {
    let root = NLCreate(1.0);
    let mut parent = document(root);
    for (i, w) in wrappers.iter().enumerate() {
        let n = node(w, 10 + i);
        add(parent, &[n]);
        parent = n;
    }
    let g = node(class, 1);
    add(parent, &[g]);
    add(g, &[node("c", 2)]);
    solve(root);
    (root, g)
}

/// The heights of the box (and of its innermost wrapper, which takes its height) at 0, 250, 500,
/// 750 and 1000 ms of an opening, then of a closing.
fn open_and_close(wrappers: &[&str]) -> (Vec<f32>, Vec<f32>) {
    setup(WRAPPED);
    let (root, g) = opening_in(wrappers, "g");
    let inner = 10 + wrappers.len() - 1;
    let mut sample = |start: f64| {
        [0.0, 0.25, 0.5, 0.75, 1.0]
            .iter()
            .map(|t| {
                nuc_motion_tick(start + t);
                let h = size_of(1).1;
                assert_eq!(size_of(inner).1, h, "the wrapper takes the box's height");
                h
            })
            .collect::<Vec<_>>()
    };
    at(500.0);
    set_class(g, "g open");
    solve(root);
    let opening = sample(500.0);
    at(502.0);
    set_class(g, "g");
    solve(root);
    let closing = sample(502.0);
    (opening, closing)
}

/// Chrome 158, the same markup: opening 0/25/50/75/100, closing 100/75/50/25/0 (linear). The
/// box's percentage basis (its parent's height) is indefinite, which the interpolated size
/// (`calc-size(auto, size * t)`) doesn't read: it is a length all the same.
#[test]
fn a_height_transitions_to_auto_inside_a_block_parent_without_a_height() {
    let (opening, closing) = open_and_close(&["block"]);
    assert_eq!(opening, [0.0, 25.0, 50.0, 75.0, 100.0]);
    assert_eq!(closing, [100.0, 75.0, 50.0, 25.0, 0.0]);
}

#[test]
fn a_height_transitions_to_auto_inside_a_flex_column_without_a_height() {
    let (opening, closing) = open_and_close(&["flex"]);
    assert_eq!(opening, [0.0, 25.0, 50.0, 75.0, 100.0]);
    assert_eq!(closing, [100.0, 75.0, 50.0, 25.0, 0.0]);
}

#[test]
fn a_height_transitions_to_auto_nested_twice() {
    let (opening, closing) = open_and_close(&["block", "flex"]);
    assert_eq!(opening, [0.0, 25.0, 50.0, 75.0, 100.0]);
    assert_eq!(closing, [100.0, 75.0, 50.0, 25.0, 0.0]);
    let (opening, closing) = open_and_close(&["row", "block"]);
    assert_eq!(opening, [0.0, 25.0, 50.0, 75.0, 100.0]);
    assert_eq!(closing, [100.0, 75.0, 50.0, 25.0, 0.0]);
}

/// A `calc-size()` without a percentage is a length in a parent without a height; one with a
/// percentage behaves as `auto` there, as a percentage height does (CSS 2 §10.5). Chrome 158
/// (conformance/css/paint-chrome.ts `calc-size/in-auto-parent`): 50, 100 and 100, each parent
/// as high as its box.
#[test]
fn calc_size_in_a_parent_without_a_height() {
    setup(
        ".half { height: calc-size(auto, size / 2); } .pct { height: calc-size(auto, size + 10%); } \
         .p { height: 50%; } .c { height: 100px; } .block { display: block; }",
    );
    let root = NLCreate(1.0);
    let doc = document(root);
    for (i, class) in ["half", "pct", "p"].iter().enumerate() {
        let wrapper = node("", 10 + i);
        let b = node(class, 1 + i);
        add(doc, &[wrapper]);
        add(wrapper, &[b]);
        add(b, &[node("c", 20 + i)]);
    }
    solve(root);
    let heights = (0..3).map(|i| (size_of(1 + i).1, size_of(10 + i).1)).collect::<Vec<_>>();
    assert_eq!(heights, [(50.0, 50.0), (100.0, 100.0), (100.0, 100.0)]);
}

#[test]
fn a_delayed_width_transition_wakes_once_without_holding_frames() {
    setup(
        ".a { width: 50px; height: 20px; transition: width 300ms linear 10s; } \
         .a.wide { width: 200px; } \
         .z { width: 50px; height: 20px; transition: width 0s 10s; } \
         .z.wide { width: 200px; }",
    );
    let root = NLCreate(1.0);
    let a = node("a", 1);
    add(root, &[a]);
    solve(root);
    assert_eq!(size_of(1).0, 50.0);
    scheduled();

    at(200.0);
    set_class(a, "a wide");
    solve(root);
    assert_eq!(size_of(1).0, 50.0);
    assert_eq!(scheduled(), [(2, 10.0)], "delay schedules one wake, not frames");

    // An early tick during the delay does not start frames and keeps the remaining delay.
    nuc_motion_tick(205.0);
    assert_eq!(size_of(1).0, 50.0);
    assert_eq!(scheduled(), [(2, 5.0)]);

    // At the exact end of the delay (`t == 0`), active frames start without looping wakes.
    nuc_motion_tick(210.0);
    assert_eq!(size_of(1).0, 50.0);
    assert_eq!(scheduled(), [(1, 0.0)]);

    nuc_motion_tick(210.15);
    assert!((size_of(1).0 - 125.0).abs() <= 1.0, "got {}", size_of(1).0);
    assert!(scheduled().is_empty());

    nuc_motion_tick(210.3);
    assert_eq!(size_of(1).0, 200.0);
    assert_eq!(scheduled(), [(0, 0.0)]);

    // Zero duration with positive delay jumps at the single wake without ever asking for frames.
    let z = node("z", 2);
    add(root, &[z]);
    solve(root);
    assert_eq!(size_of(2).0, 50.0);
    scheduled();

    at(300.0);
    set_class(z, "z wide");
    solve(root);
    assert_eq!(size_of(2).0, 50.0);
    assert_eq!(scheduled(), [(2, 10.0)]);

    nuc_motion_tick(310.0);
    assert_eq!(size_of(2).0, 200.0);
    assert!(
        scheduled().is_empty(),
        "one-shot wake fired and nothing else needs scheduling"
    );
}

#[test]
fn a_delayed_font_size_transition_wakes_once_without_holding_frames() {
    setup(
        ".t { font-size: 10px; transition: font-size 300ms linear 10s; } \
         .t.big { font-size: 20px; }",
    );
    let root = NLCreate(1.0);
    let t = label("t", 1);
    add(root, &[t]);
    solve(root);
    assert_eq!(last_painted(1, StyleProp::FontSize), Some(num(10.0)));
    take();
    scheduled();

    at(200.0);
    set_class(t, "t big");
    solve(root);
    assert!(matches!(
        last_painted(1, StyleProp::FontSize),
        None | Some(StyleValue::Number(10.0))
    ));
    assert_eq!(scheduled(), [(2, 10.0)], "delay schedules one wake, not frames");

    // Halfway through the delay: still no frames.
    nuc_motion_tick(205.0);
    assert_eq!(scheduled(), [(2, 5.0)]);

    // At the end of the delay: frames begin.
    nuc_motion_tick(210.0);
    assert_eq!(scheduled(), [(1, 0.0)]);

    nuc_motion_tick(210.15);
    assert_eq!(last_painted(1, StyleProp::FontSize), Some(num(15.0)));

    nuc_motion_tick(210.3);
    assert_eq!(last_painted(1, StyleProp::FontSize), Some(num(20.0)));
    assert_eq!(scheduled(), [(0, 0.0)]);
}

#[test]
fn holding_and_animating_lists_survive_churn_retarget_hide_and_destroy() {
    setup(
        ".a { width: 40px; height: 20px; mix-blend-mode: normal; \
              transition: width 1s linear, mix-blend-mode 1s linear allow-discrete, display 1s allow-discrete; } \
         .a.on { width: 140px; mix-blend-mode: multiply; } \
         .a.gone { display: none; }",
    );
    let root = NLCreate(1.0);
    let mut nodes: Vec<*mut Node> = (0..12).map(|i| node("a", i + 1)).collect();
    add(root, &nodes);
    solve(root);

    // Put all 12 nodes on both `holding` (discrete flip) and `animating` (width).
    at(100.0);
    for &n in &nodes {
        set_class(n, "a on");
    }
    solve(root);

    // Retarget even nodes, hide a few, destroy some mid-flight, and tick across flips.
    at(100.2);
    for (i, &n) in nodes.iter().enumerate() {
        match i % 4 {
            0 => set_class(n, "a"),
            1 => set_class(n, "a gone"),
            _ => {}
        }
    }
    solve(root);
    nuc_motion_tick(100.25);

    // Destroy nodes from the front, middle, and end while listed.
    for idx in [11, 5, 0] {
        let n = nodes.remove(idx);
        unsafe {
            NLRemoveChild(root, n);
            NLDestroy(n);
        }
    }
    solve(root);

    // Re-enter hidden nodes and churn transitions again across several ticks.
    at(100.4);
    for &n in &nodes {
        set_class(n, "a on");
    }
    solve(root);
    nuc_motion_tick(100.6);
    nuc_motion_tick(101.0);
    nuc_motion_tick(102.0);
    nuc_motion_tick(103.0);

    // Every remaining node has settled at its target width (140px).
    for (i, &n) in nodes.iter().enumerate() {
        let _ = (i, n);
    }
    // Check that surviving owners settled at 140px.
    for owner in [2usize, 3, 4, 5, 7, 8, 9, 10, 11] {
        assert_eq!(size_of(owner).0, 140.0, "owner {owner}");
    }
    for n in nodes {
        unsafe { NLDestroy(n) };
    }
    unsafe { NLDestroy(root) };
}

#[test]
fn repeated_delivery_with_same_box_sends_no_new_animations_and_resize_updates_same_id() {
    setup(
        "@keyframes slide { from { opacity: 0; } to { opacity: 1; translate: 50% 0; } } \
         .a { width: 100px; height: 40px; animation: slide 1s linear; } \
         .a.wide { width: 200px; }",
    );
    let root = NLCreate(1.0);
    let a = node("a", 1);
    add(root, &[a]);
    at(100.0);
    solve(root);
    let first = take();
    let first_id = first
        .iter()
        .find_map(|g| match g {
            Got::Motion(1, recs) => recs.iter().find_map(|r| match r {
                Record::Animations(list) => list.first().map(|a| a.id),
                _ => None,
            }),
            _ => None,
        })
        .expect("initial Animations record");

    // Repeated solve with the exact same box sends no new Animations record.
    at(100.2);
    set_class(a, "a");
    solve(root);
    assert!(
        take().is_empty(),
        "repeated delivery with unchanged box sends nothing"
    );

    // Resize updates the box-dependent frame and sends one updated record with the same id.
    at(100.4);
    set_class(a, "a wide");
    solve(root);
    let resized = take();
    let anims: Vec<_> = resized
        .iter()
        .filter_map(|g| match g {
            Got::Motion(1, recs) => Some(recs),
            _ => None,
        })
        .flatten()
        .filter_map(|r| match r {
            Record::Animations(list) => Some(list),
            _ => None,
        })
        .collect();
    assert_eq!(anims.len(), 1, "one updated Animations record on resize");
    assert_eq!(anims[0][0].id, first_id, "run keeps its id across resize");
}

#[test]
fn a_held_discrete_transition_survives_an_unrelated_change_before_its_flip() {
    setup(
        ".a { width: 40px; height: 40px; mix-blend-mode: normal; opacity: 1; \
              transition: mix-blend-mode 1s linear allow-discrete; } \
         .a.on { mix-blend-mode: multiply; } \
         .a.dim { opacity: 0.5; }",
    );
    let root = NLCreate(1.0);
    let a = node("a", 1);
    add(root, &[a]);
    at(100.0);
    solve(root);
    take();

    // Hold 0 -> 1 until t = 100.5.
    at(100.0);
    set_class(a, "a on");
    solve(root);
    assert!(take().is_empty(), "discrete change is held before flip");

    // Another property changes before the flip; the held flip must survive.
    at(100.2);
    set_class(a, "a on dim");
    solve(root);
    let mid = take();
    assert!(
        !mid.iter().any(|g| matches!(g, Got::Paint(1, ps) if ps.iter().any(|(p, _)| *p == StyleProp::MixBlendMode))),
        "held property does not paint early"
    );

    // Tick after the flip: the held mix-blend-mode goes out.
    nuc_motion_tick(100.6);
    let after = take();
    assert!(
        after.iter().any(|g| matches!(g, Got::Paint(1, ps) if ps.iter().any(|(p, _)| *p == StyleProp::MixBlendMode))),
        "held value must be delivered after its flip: {after:?}"
    );
}

#[test]
fn a_discrete_hold_interrupting_a_continuous_transition_cancels_first() {
    setup(
        ".a { width: 40px; height: 40px; box-shadow: 0 0 0 #000000; \
              transition: box-shadow 1s linear allow-discrete; } \
         .a.mid { box-shadow: 0 4px 8px #000000; } \
         .a.inset { box-shadow: inset 0 2px 4px #ff0000; }",
    );
    let root = NLCreate(1.0);
    let a = node("a", 1);
    add(root, &[a]);
    at(100.0);
    solve(root);
    take();

    // Start a continuous box-shadow transition (non-inset -> non-inset).
    at(100.0);
    set_class(a, "a mid");
    solve(root);
    let started = take();
    assert!(
        started.iter().any(|g| matches!(
            g,
            Got::Motion(1, recs) if recs.iter().any(|r| matches!(r, Record::Transition(t) if t.style == StyleProp::BoxShadow))
        )),
        "continuous box-shadow transition started: {started:?}"
    );

    // Interrupt at t = 100.2 with an inset shadow (non-interpolable, held with allow-discrete):
    // must emit Cancel(BoxShadow) immediately and hold the inset shadow until half duration (100.7).
    at(100.2);
    set_class(a, "a inset");
    solve(root);
    let interrupted = take();
    assert!(
        interrupted.iter().any(|g| matches!(
            g,
            Got::Motion(1, recs) if recs.contains(&Record::Cancel(StyleProp::BoxShadow))
        )),
        "expected Cancel(BoxShadow) when Hold interrupts running continuous transition: {interrupted:?}"
    );
    assert!(
        !interrupted.iter().any(|g| matches!(
            g,
            Got::Paint(1, ps) if ps.iter().any(|(p, _)| *p == StyleProp::BoxShadow)
        )),
        "inset shadow must be held until flip: {interrupted:?}"
    );

    // Still before the flip at t = 100.6.
    nuc_motion_tick(100.6);
    assert!(take().is_empty(), "must not flip before half duration");

    // After the flip at t = 100.75: inset shadow is painted.
    nuc_motion_tick(100.75);
    let flipped = take();
    assert!(
        flipped.iter().any(|g| matches!(
            g,
            Got::Paint(1, ps) if ps.iter().any(|(p, _)| *p == StyleProp::BoxShadow)
        )),
        "inset shadow must flip at half duration: {flipped:?}"
    );
}

#[test]
fn unregistering_and_reregistering_animator_resets_schedule_and_asks_for_frames_again() {
    setup(
        ".a { width: 50px; height: 20px; transition: width 1s linear; } \
         .a.wide { width: 200px; }",
    );
    let root = NLCreate(1.0);
    let a = node("a", 1);
    add(root, &[a]);
    at(100.0);
    solve(root);
    scheduled();

    // Start a layout transition: asks for `Frames` (mode 1).
    at(100.0);
    set_class(a, "a wide");
    solve(root);
    assert_eq!(scheduled(), [(1, 0.0)]);

    // Unregister, then re-register the animator, and trigger a new layout decision:
    // `scheduled` was reset to `Off`, so `schedule(Frames)` must be emitted again.
    nuc_set_animator(None, None, None, None);
    nuc_set_animator(Some(now), Some(motion), Some(schedule), Some(event));
    at(100.2);
    set_class(a, "a");
    solve(root);
    assert_eq!(
        scheduled(),
        [(1, 0.0)],
        "re-registered animator must receive schedule(Frames) again"
    );
}






