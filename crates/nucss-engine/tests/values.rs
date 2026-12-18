//! The values JS reads (`nuc_root_value`, docs/JS-VALUES.md): the document root's custom
//! properties, typed, through the C API.

use std::cell::{Cell, RefCell};
use std::ffi::{c_char, c_void};
use std::path::Path;

use css_motion::wire::Record;
use css_paint::StyleValue;
use css_schema::{ColorRole, StyleProp};
use nucss_engine::Node;
use nucss_engine::css_ffi::*;
use nucss_engine::ffi::*;
use nucss_engine::motion_ffi::*;
use nucss_engine::values_ffi::*;

#[derive(Debug, PartialEq)]
enum V {
    None,
    Color(u32),
    Number(f64),
    Text(String),
}

fn value(name: &str) -> V {
    let (mut rgba, mut number, mut text, mut len) = (0u32, 0f64, std::ptr::null(), 0usize);
    let kind = unsafe { nuc_root_value(name.as_ptr().cast(), name.len(), &mut rgba, &mut number, &mut text, &mut len) };
    match kind {
        NUC_VALUE_NONE => V::None,
        NUC_VALUE_COLOR => V::Color(rgba),
        NUC_VALUE_NUMBER => V::Number(number),
        NUC_VALUE_TEXT => {
            let bytes = unsafe { std::slice::from_raw_parts(text.cast::<u8>(), len) };
            V::Text(String::from_utf8(bytes.to_vec()).unwrap())
        }
        k => panic!("kind {k}"),
    }
}

fn load(css: &str) {
    let compiled = css_compiler::compile(&[("app.css", css)]).unwrap_or_else(|e| panic!("{e:?}"));
    let bytes = postcard::to_allocvec(&compiled.sheet).unwrap();
    assert_eq!(unsafe { nuc_set_stylesheet(bytes.as_ptr(), bytes.len()) }, 0);
}

fn phone() {
    nuc_set_environment(390.0, 844.0, false, 1.0, 0.0, 0.0, 0.0, 0.0);
}

#[test]
fn nothing_before_a_stylesheet() {
    assert_eq!(value("--x"), V::None);
}

#[test]
fn typed_values_of_the_root() {
    phone();
    load(
        ":root { --len: 16px; --red: #ff0000; --weight: bold; --cols: 2; --rem: 1rem; \
                 --mix: calc(1rem + 10vw); --pct: 50%; --list: a, b c; --oklch: oklch(0.628 0.2577 29.23); \
                 --half: rgb(0 0 255 / 50%); --wide: color(display-p3 1 0 0); --neg: -4px; --zero: 0; \
                 --font: \"Inter\", sans-serif; --auto: auto }",
    );
    assert_eq!(value("--len"), V::Number(16.0));
    assert_eq!(value("--red"), V::Color(0xff0000ff));
    assert_eq!(value("--weight"), V::Text("bold".into()));
    assert_eq!(value("--cols"), V::Number(2.0));
    assert_eq!(value("--rem"), V::Number(16.0));
    assert_eq!(value("--mix"), V::Number(55.0), "16 + 10 % of 390");
    assert_eq!(value("--pct"), V::Text("50%".into()), "a percentage of nothing");
    assert_eq!(value("--list"), V::Text("a, b c".into()));
    assert_eq!(value("--oklch"), V::Color(0xff0000ff));
    assert_eq!(value("--half"), V::Color(0x0000ff80));
    // display-p3 red is outside sRGB: CSS Color 4 §13.2's gamut mapping (chroma reduced in OKLCh
    // to a just-noticeable difference), not clipping.
    assert_eq!(value("--wide"), V::Color(0xff0b0cff));
    assert_eq!(value("--neg"), V::Number(-4.0));
    assert_eq!(value("--zero"), V::Number(0.0));
    assert_eq!(value("--font"), V::Text("\"Inter\", sans-serif".into()));
    assert_eq!(value("--auto"), V::Text("auto".into()));
    assert_eq!(value("--missing"), V::None);
    // A text scale makes `rem` larger; the listener-free path reads it at once.
    nuc_set_environment(390.0, 844.0, false, 1.5, 0.0, 0.0, 0.0, 0.0);
    assert_eq!(value("--rem"), V::Number(24.0));
}

#[test]
fn the_rules_a_root_without_class_matches() {
    phone();
    load(
        "* { --star: 1; } :root { --root: 2; --over: 3; } .app { --class: 4; --over: 5; } \
         @media (min-width: 600px) { :root { --cols: 3; } } \
         @media (prefers-color-scheme: dark) { :root { --dark: 1; } }",
    );
    assert_eq!(value("--star"), V::Number(1.0));
    assert_eq!(value("--root"), V::Number(2.0));
    assert_eq!(value("--over"), V::Number(3.0), "a class rule doesn't reach the document root");
    assert_eq!(value("--class"), V::None);
    assert_eq!(value("--cols"), V::None);
    assert_eq!(value("--dark"), V::None);
    nuc_set_environment(800.0, 600.0, true, 1.0, 0.0, 0.0, 0.0, 0.0);
    assert_eq!(value("--cols"), V::Number(3.0), "the CSS way to a breakpoint in JS");
    assert_eq!(value("--dark"), V::Number(1.0));
    nuc_set_dark(false);
    assert_eq!(value("--dark"), V::None);
}

#[test]
fn light_dark_by_the_roots_scheme() {
    phone();
    load(":root { --ink: light-dark(#000, #fff); --gap: light-dark(4px, 8px); }");
    assert_eq!(value("--ink"), V::Color(0x000000ff));
    assert_eq!(value("--gap"), V::Number(4.0));
    nuc_set_dark(true);
    assert_eq!(value("--ink"), V::Color(0xffffffff));
    assert_eq!(value("--gap"), V::Number(8.0));
    // The root's own `color-scheme` forces it, as on the web.
    load(":root { color-scheme: light; --ink: light-dark(#000, #fff); }");
    assert_eq!(value("--ink"), V::Color(0x000000ff));
}

#[test]
fn registered_properties_compute_to_their_syntax() {
    phone();
    load("@property --size { syntax: '<length>'; inherits: true; initial-value: 0px; } \
          @property --tone { syntax: '<color>'; inherits: true; initial-value: red; } \
          :root { --size: 2rem; }");
    assert_eq!(value("--size"), V::Number(32.0));
    assert_eq!(value("--tone"), V::Color(0xff0000ff), "the initial value");
}

thread_local! {
    static ASKED: RefCell<Vec<(StyleValue, bool)>> = const { RefCell::new(Vec::new()) };
    static CALLS: Cell<u32> = const { Cell::new(0) };
}

unsafe extern "C" fn resolver(bytes: *const u8, len: usize, dark: bool) -> u32 {
    let b = unsafe { std::slice::from_raw_parts(bytes, len) };
    let (v, used) = css_paint::wire::read_style_value_prefix(b).unwrap().unwrap();
    assert_eq!(used, len);
    ASKED.with(|a| a.borrow_mut().push((v, dark)));
    if dark { 0xffffffff } else { 0x112233ff }
}

#[test]
fn roles_are_resolved_by_the_host_in_the_roots_scheme() {
    phone();
    load(":root { --fg: var(--label); --sys: Canvas; --soft: color-mix(in srgb, var(--accent) 50%, white); }");
    // No resolver: what is left is the text.
    assert_eq!(value("--fg"), V::Text("var(--label)".into()));
    nuc_set_color_resolver(Some(resolver));
    assert_eq!(value("--fg"), V::Color(0x112233ff));
    assert_eq!(value("--sys"), V::Color(0x112233ff));
    assert!(matches!(value("--soft"), V::Color(_)));
    nuc_set_dark(true);
    assert_eq!(value("--fg"), V::Color(0xffffffff));
    let asked = ASKED.with(|a| a.take());
    assert_eq!(asked[0], (StyleValue::ColorRole(ColorRole::Label), false));
    assert_eq!(asked[1], (StyleValue::ColorRole(ColorRole::Background), false));
    assert!(matches!(asked[2].0, StyleValue::Mix(_)), "{:?}", asked[2]);
    assert_eq!(asked[3], (StyleValue::ColorRole(ColorRole::Label), true));
    nuc_set_color_resolver(None);
}

unsafe extern "C" fn listener() {
    CALLS.with(|c| c.set(c.get() + 1));
    // A listener reads the values back at once: no engine state is borrowed.
    let _ = value("--x");
}

#[test]
fn the_listener_hears_every_change_once() {
    phone();
    nuc_set_values_listener(Some(listener));
    let calls = || CALLS.with(Cell::get);
    load(":root { --x: 1; }");
    assert_eq!(calls(), 1);
    nuc_set_dark(true);
    assert_eq!(calls(), 2);
    nuc_set_dark(true);
    assert_eq!(calls(), 2, "no change, no call");
    nuc_set_window(800.0, 600.0, 1.0, 0.0, 0.0, 0.0, 0.0);
    assert_eq!(calls(), 3);
    nuc_set_window(800.0, 600.0, 1.0, 0.0, 0.0, 0.0, 0.0);
    assert_eq!(calls(), 3);
    nuc_values_changed();
    assert_eq!(calls(), 4);
    nuc_set_values_listener(None);
    nuc_values_changed();
    assert_eq!(calls(), 4);
}

/// The document root has exactly the custom properties a real root without `className` gets, for
/// every sheet of the Chrome harness and the gallery's.
#[test]
fn the_document_root_equals_a_real_root() {
    let root_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let corpus = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/wire/chrome-scenarios.css.txt")).unwrap();
    let mut sheets: Vec<String> = corpus
        .split("\n=== ")
        .skip(1)
        .map(|s| s.split_once('\n').map_or("", |(_, t)| t).to_owned())
        .collect();
    let mut gallery = std::fs::read_to_string(root_dir.join("packages/nitro-ui/base.css")).unwrap();
    let mut files: Vec<_> = std::fs::read_dir(root_dir.join("bench/src/gallery/css")).unwrap().map(|e| e.unwrap().path()).collect();
    files.sort();
    for f in files.iter().filter(|f| f.extension().is_some_and(|x| x == "css")) {
        gallery.push_str(&std::fs::read_to_string(f).unwrap());
    }
    sheets.push(gallery);
    let mut with_vars = 0;
    for (i, css) in sheets.iter().enumerate() {
        let Ok(compiled) = css_compiler::compile(&[("app.css", css.as_str())]) else { continue };
        let bytes = postcard::to_allocvec(&compiled.sheet).unwrap();
        assert_eq!(unsafe { nuc_set_stylesheet(bytes.as_ptr(), bytes.len()) }, 0);
        for dark in [false, true] {
            nuc_set_environment(500.0, 300.0, dark, 1.0, 0.0, 0.0, 0.0, 0.0);
            let real = NLCreate(1.0);
            unsafe { NLSolve(real, 500.0, 300.0) };
            let of_real = unsafe { nucss_engine::custom_properties_of(real) };
            let of_doc = unsafe { nucss_engine::document_root_properties() };
            assert_eq!(of_doc, of_real, "sheet {i}, dark {dark}");
            with_vars += usize::from(!of_real.is_empty());
            unsafe { NLDestroy(real) };
        }
    }
    assert!(with_vars > 2, "the corpus has roots with custom properties ({with_vars})");
}

/// Text serialization round-trips: the text of every custom property in the corpus, read again by
/// the compiler, gives the same tokens.
#[test]
fn css_text_round_trips() {
    let corpus = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/wire/chrome-scenarios.css.txt")).unwrap();
    let mut seen = 0;
    for section in corpus.split("\n=== ").skip(1) {
        let text = section.split_once('\n').map_or("", |(_, t)| t);
        let Ok(compiled) = css_compiler::compile(&[("app.css", text)]) else { continue };
        for rule in &compiled.sheet.rules {
            for d in &rule.custom {
                let css = css_schema::Component::css_text(&d.value);
                let again = css_compiler::compile(&[("x.css", &format!(":root {{ {}: {css}; }}", d.name))]).unwrap();
                assert_eq!(again.sheet.rules[0].custom[0].value, d.value, "{} → {css}", d.name);
                seen += 1;
            }
        }
    }
    assert!(seen > 10, "{seen}");
}

#[test]
fn prefers_contrast_reaches_media_and_the_listener() {
    phone();
    load(":root { --edge: 1px; } @media (prefers-contrast: more) { :root { --edge: 2px; } }");
    nuc_set_values_listener(Some(listener));
    let calls = || CALLS.with(Cell::get);
    let start = calls();
    assert_eq!(value("--edge"), V::Number(1.0));
    nuc_set_contrast(1);
    assert_eq!(value("--edge"), V::Number(2.0));
    assert_eq!(calls(), start + 1);
    nuc_set_contrast(1);
    assert_eq!(calls(), start + 1);
    nuc_set_contrast(0);
    assert_eq!(value("--edge"), V::Number(1.0));
    nuc_set_values_listener(None);
}

/// `useCSSVariable` of a role's name that the stylesheet declares at the root gives the author's
/// value, as the cascade does (docs/JS-VALUES.md); undeclared, the role, resolved by the host.
#[test]
fn a_role_s_name_declared_at_the_root_reads_as_the_author_s_value() {
    phone();
    load(":root { --background: #112233; }");
    assert_eq!(value("--background"), V::Color(0x112233ff));
    assert_eq!(value("--accent"), V::None);
}

fn set_var(n: *mut Node, name: &str, val: Option<&str>) -> bool {
    unsafe {
        match val {
            Some(v) => nuc_node_set_var(n, name.as_ptr().cast(), name.len(), v.as_ptr().cast(), v.len()),
            None => nuc_node_set_var(n, name.as_ptr().cast(), name.len(), std::ptr::null(), 0),
        }
    }
}

fn view_node(class: &str, owner: usize) -> *mut Node {
    let n = NLCreate(1.0);
    unsafe {
        nuc_node_set_element(n, 1);
        nuc_node_set_class_name(n, class.as_ptr().cast(), class.len());
        NLSetFrameCallback(n, owner as *mut c_void, Some(noop_frame));
    }
    n
}

thread_local! {
    static PAINT_LOG: RefCell<Vec<(usize, Vec<(StyleProp, StyleValue)>)>> = const { RefCell::new(Vec::new()) };
    static MOTION_LOG: RefCell<Vec<(usize, Vec<Record>)>> = const { RefCell::new(Vec::new()) };
    static CLOCK: Cell<f64> = const { Cell::new(10.0) };
}

unsafe extern "C" fn noop_frame(_: *mut c_void, _: f32, _: f32, _: f32, _: f32) {}
unsafe extern "C" fn log_paint(owner: *mut c_void, bytes: *const u8, len: usize) {
    let records = css_paint::decode(unsafe { std::slice::from_raw_parts(bytes, len) }).unwrap();
    PAINT_LOG.with(|p| p.borrow_mut().push((owner as usize, records)));
}
unsafe extern "C" fn log_resized(_: *mut c_void) {}
unsafe extern "C" fn log_text(_: *mut c_void) {}
unsafe extern "C" fn test_now() -> f64 {
    CLOCK.with(Cell::get)
}
unsafe extern "C" fn log_motion(owner: *mut c_void, bytes: *const u8, len: usize) {
    let records = css_motion::wire::decode(unsafe { std::slice::from_raw_parts(bytes, len) }).unwrap();
    MOTION_LOG.with(|m| m.borrow_mut().push((owner as usize, records)));
}
unsafe extern "C" fn log_schedule(_: u8, _: f64) {}
unsafe extern "C" fn log_event(_: *mut Node, _: u8, _: *const c_char, _: usize, _: f64) {}

fn take_paint() -> Vec<(usize, Vec<(StyleProp, StyleValue)>)> {
    PAINT_LOG.with(|p| std::mem::take(&mut *p.borrow_mut()))
}
fn take_motion() -> Vec<(usize, Vec<Record>)> {
    MOTION_LOG.with(|m| std::mem::take(&mut *m.borrow_mut()))
}

#[test]
fn inline_var_cascade_priority_inheritance_and_removal() {
    phone();
    load(
        ".a.b.c { --w: 20px; --imp: 30px !important; width: var(--w); height: var(--imp); } \
         .child { width: var(--w); }",
    );
    let root = NLCreate(1.0);
    let box_el = view_node("a b c", 1);
    let child = view_node("child", 2);
    unsafe {
        NLAppendChild(box_el, child);
        NLAppendChild(root, box_el);
        NLSolve(root, 400.0, 400.0);
        NLApplyLayout(root);
    }
    assert_eq!(unsafe { NLGetFrame(box_el) }.width, 20.0);
    assert_eq!(unsafe { NLGetFrame(box_el) }.height, 30.0);
    assert_eq!(unsafe { NLGetFrame(child) }.width, 20.0);

    // Inline beats high-specificity normal rule, loses to !important, and inherits to child.
    assert!(set_var(box_el, "--w", Some("75px")));
    assert!(set_var(box_el, "--imp", Some("99px")));
    // Invalid syntax and non-custom names are rejected without changing previous values.
    assert!(!set_var(box_el, "w", Some("10px")));
    assert!(!set_var(box_el, "--w", Some("rgb(")));
    unsafe {
        NLSolve(root, 400.0, 400.0);
        NLApplyLayout(root);
    }
    assert_eq!(unsafe { NLGetFrame(box_el) }.width, 75.0);
    assert_eq!(unsafe { NLGetFrame(box_el) }.height, 30.0);
    assert_eq!(unsafe { NLGetFrame(child) }.width, 75.0);

    // Removal via NULL and "" restores stylesheet value.
    assert!(set_var(box_el, "--w", None));
    unsafe {
        NLSolve(root, 400.0, 400.0);
        NLApplyLayout(root);
    }
    assert_eq!(unsafe { NLGetFrame(box_el) }.width, 20.0);
    assert_eq!(unsafe { NLGetFrame(child) }.width, 20.0);

    assert!(set_var(box_el, "--w", Some("50px")));
    unsafe {
        NLSolve(root, 400.0, 400.0);
        NLApplyLayout(root);
    }
    assert_eq!(unsafe { NLGetFrame(box_el) }.width, 50.0);
    assert!(set_var(box_el, "--w", Some("")));
    unsafe {
        NLSolve(root, 400.0, 400.0);
        NLApplyLayout(root);
    }
    assert_eq!(unsafe { NLGetFrame(box_el) }.width, 20.0);
    unsafe {
        NLDestroy(child);
        NLDestroy(box_el);
        NLDestroy(root);
    }
}

#[test]
fn inline_var_at_property_typed_inherits_false_and_expressions() {
    phone();
    load(
        "@property --len { syntax: '<length>'; inherits: true; initial-value: 10px; } \
         @property --local { syntax: '<length>'; inherits: false; initial-value: 5px; } \
         .p { font-size: 20px; width: var(--len); height: var(--local); } \
         .c { width: calc(var(--len) + var(--local)); background-color: color-mix(in srgb, var(--tint, #000000) 50%, #ffffff); } \
         @container style(--mode: compact) { .c { padding-left: 12px; } }",
    );
    nuc_set_painter(Some(log_paint), Some(log_resized), Some(log_text));
    take_paint();
    let root = NLCreate(1.0);
    let p = view_node("p", 1);
    let c = view_node("c", 2);
    unsafe {
        NLAppendChild(p, c);
        NLAppendChild(root, p);
    }
    // 2em on .p (font-size: 20px) canonicalizes to 40px and inherits to .c.
    assert!(set_var(p, "--len", Some("2em")));
    // --local has inherits: false -> 30px on .p, initial 5px on .c.
    assert!(set_var(p, "--local", Some("30px")));
    assert!(set_var(p, "--tint", Some("light-dark(#ff0000, #0000ff)")));
    assert!(set_var(p, "--mode", Some("compact")));
    unsafe {
        NLSolve(root, 400.0, 400.0);
        NLApplyLayout(root);
    }
    assert_eq!(unsafe { NLGetFrame(p) }.width, 40.0);
    assert_eq!(unsafe { NLGetFrame(p) }.height, 30.0);
    assert_eq!(unsafe { NLGetFrame(c) }.width, 57.0, "40px inherited + 5px initial + 12px padding-left");
    assert_eq!(unsafe { NLGetInsets(c) }.left, 12.0, "@container style(--mode: compact)");

    // Invalid typed @property value falls back to initial value (10px).
    assert!(set_var(p, "--len", Some("not-a-length")));
    assert!(set_var(p, "--mode", Some("expanded")));
    unsafe {
        NLSolve(root, 400.0, 400.0);
        NLApplyLayout(root);
    }
    assert_eq!(unsafe { NLGetFrame(p) }.width, 10.0);
    assert_eq!(unsafe { NLGetFrame(c) }.width, 15.0);
    assert_eq!(unsafe { NLGetInsets(c) }.left, 0.0);
    nuc_set_painter(None, None, None);
    unsafe {
        NLDestroy(c);
        NLDestroy(p);
        NLDestroy(root);
    }
}

#[test]
fn inline_var_revert_and_revert_layer() {
    phone();
    load(
        "@layer base { .a { --x: 10px; } } \
         .p { --x: 40px; } \
         .a { --x: 20px; width: var(--x); }",
    );
    let root = NLCreate(1.0);
    let p = view_node("p", 1);
    let a = view_node("a", 2);
    unsafe {
        NLAppendChild(p, a);
        NLAppendChild(root, p);
    }
    // Inline `revert-layer` rolls back inline layer to unlayered author rule (20px).
    assert!(set_var(a, "--x", Some("revert-layer")));
    unsafe {
        NLSolve(root, 400.0, 400.0);
        NLApplyLayout(root);
    }
    assert_eq!(unsafe { NLGetFrame(a) }.width, 20.0);

    // Inline `revert` drops all author rules and inherits from `.p` (40px).
    assert!(set_var(a, "--x", Some("revert")));
    unsafe {
        NLSolve(root, 400.0, 400.0);
        NLApplyLayout(root);
    }
    assert_eq!(unsafe { NLGetFrame(a) }.width, 40.0);
    unsafe {
        NLDestroy(a);
        NLDestroy(p);
        NLDestroy(root);
    }
}

#[test]
fn inline_var_on_document_root_restyles_trees_and_notifies_listener() {
    phone();
    load(".box { width: var(--size, 10px); }");
    let root = NLCreate(1.0);
    let b = view_node("box", 1);
    let root2 = NLCreate(1.0);
    let b2 = view_node("box", 2);
    unsafe {
        NLAppendChild(root, b);
        NLSolve(root, 400.0, 400.0);
        NLApplyLayout(root);
        NLAppendChild(root2, b2);
        NLSolve(root2, 400.0, 400.0);
        NLApplyLayout(root2);
    }
    assert_eq!(unsafe { NLGetFrame(b) }.width, 10.0);
    assert_eq!(unsafe { NLGetFrame(b2) }.width, 10.0);
    nuc_set_values_listener(Some(listener));
    let before = CALLS.with(Cell::get);
    let doc = nuc_document_root();
    assert!(set_var(doc, "--size", Some("64px")));
    assert_eq!(value("--size"), V::Number(64.0));
    assert_eq!(unsafe { NLGetFrame(b) }.width, 64.0);
    assert_eq!(unsafe { NLGetFrame(b2) }.width, 64.0);
    assert_eq!(CALLS.with(Cell::get), before + 1);

    // Removing restores fallback across all solved roots.
    assert!(set_var(doc, "--size", None));
    assert_eq!(value("--size"), V::None);
    assert_eq!(unsafe { NLGetFrame(b) }.width, 10.0);
    assert_eq!(unsafe { NLGetFrame(b2) }.width, 10.0);
    assert_eq!(CALLS.with(Cell::get), before + 2);
    nuc_set_values_listener(None);
    unsafe {
        NLDestroy(b2);
        NLDestroy(root2);
        NLDestroy(b);
        NLDestroy(root);
    }
}

#[test]
fn inline_var_triggers_css_transitions_on_dependent_properties() {
    phone();
    nuc_set_animator(Some(test_now), Some(log_motion), Some(log_schedule), Some(log_event));
    nuc_set_painter(Some(log_paint), Some(log_resized), Some(log_text));
    load(
        ".ring { \
           --p: 0.2; \
           --bg: #ff0000; \
           --w: 20px; \
           opacity: var(--p); \
           background-color: var(--bg); \
           width: var(--w); \
           height: 20px; \
           transform: translateX(calc(var(--p) * 100px)); \
           transition: opacity 200ms linear, background-color 200ms linear, width 200ms linear, transform 200ms linear; \
         }",
    );
    let root = NLCreate(1.0);
    let ring = view_node("ring", 1);
    unsafe {
        NLAppendChild(root, ring);
        NLSolve(root, 400.0, 400.0);
        NLApplyLayout(root);
    }
    take_paint();
    take_motion();

    assert!(set_var(ring, "--p", Some("0.8")));
    assert!(set_var(ring, "--bg", Some("#00ff00")));
    assert!(set_var(ring, "--w", Some("80px")));
    unsafe {
        NLSolve(root, 400.0, 400.0);
        NLApplyLayout(root);
    }
    let records: Vec<StyleProp> = take_motion()
        .into_iter()
        .flat_map(|(_, rs)| rs)
        .filter_map(|r| match r {
            Record::Transition(t) => Some(t.style),
            _ => None,
        })
        .collect();
    assert!(records.contains(&StyleProp::Opacity), "opacity transition: {records:?}");
    assert!(records.contains(&StyleProp::BackgroundColor), "bg transition: {records:?}");
    assert!(records.contains(&StyleProp::Transform), "transform transition: {records:?}");
    // Width is a layout transition driven by motion_layout (in-flight width stays at 20 on t=0).
    assert_eq!(unsafe { NLGetFrame(ring) }.width, 20.0);
    CLOCK.with(|c| c.set(10.1));
    nuc_motion_tick(10.1);
    assert!((unsafe { NLGetFrame(ring) }.width - 50.0).abs() < 1.0);

    nuc_set_animator(None, None, None, None);
    nuc_set_painter(None, None, None);
    unsafe {
        NLDestroy(ring);
        NLDestroy(root);
    }
}

#[test]
fn inline_var_preserves_style_sharing_and_local_invalidation() {
    phone();
    nuc_set_painter(Some(log_paint), Some(log_resized), Some(log_text));
    load(".card { width: var(--w, 40px); height: 20px; opacity: var(--o, 1); } .inner { height: 10px; }");
    let root = NLCreate(1.0);
    let mut cards = Vec::new();
    for i in 0..100usize {
        let card = view_node("card", i + 1);
        let inner = view_node("inner", 1000 + i);
        unsafe {
            NLAppendChild(card, inner);
            NLAppendChild(root, card);
        }
        cards.push((card, inner));
    }
    assert!(set_var(cards[0].0, "--w", Some("90px")));
    unsafe {
        NLSolve(root, 400.0, 4000.0);
        NLApplyLayout(root);
    }
    assert_eq!(unsafe { NLGetFrame(cards[0].0) }.width, 90.0);
    assert_eq!(unsafe { NLGetFrame(cards[1].0) }.width, 40.0);

    // Mutate inline var on only card 42: only card 42 repaints, none of the other 99 cards.
    take_paint();
    assert!(set_var(cards[42].0, "--o", Some("0.5")));
    unsafe {
        NLSolve(root, 400.0, 4000.0);
        NLApplyLayout(root);
    }
    let painted_owners: Vec<usize> = take_paint().into_iter().map(|(o, _)| o).collect();
    assert_eq!(painted_owners, vec![43]);

    nuc_set_painter(None, None, None);
    for (card, inner) in cards {
        unsafe {
            NLDestroy(inner);
            NLDestroy(card);
        }
    }
    unsafe { NLDestroy(root) };
}

fn node_val(n: *mut Node, name: &str) -> V {
    let (mut rgba, mut number, mut text, mut len) = (0u32, 0f64, std::ptr::null(), 0usize);
    let kind = unsafe {
        nuc_node_value(n, name.as_ptr().cast(), name.len(), &mut rgba, &mut number, &mut text, &mut len)
    };
    match kind {
        NUC_VALUE_NONE => V::None,
        NUC_VALUE_COLOR => V::Color(rgba),
        NUC_VALUE_NUMBER => V::Number(number),
        NUC_VALUE_TEXT => {
            let bytes = unsafe { std::slice::from_raw_parts(text.cast::<u8>(), len) };
            V::Text(String::from_utf8(bytes.to_vec()).unwrap())
        }
        k => panic!("kind {k}"),
    }
}

thread_local! {
    static NODE_EVENTS: RefCell<Vec<(usize, String, bool)>> = const { RefCell::new(Vec::new()) };
    static TINT: Cell<u32> = const { Cell::new(0x112233ff) };
}

unsafe extern "C" fn node_listener(n: *mut Node, name: *const c_char, len: usize, gone: bool) {
    let name = if name.is_null() || len == 0 {
        String::new()
    } else {
        let bytes = unsafe { std::slice::from_raw_parts(name.cast::<u8>(), len) };
        String::from_utf8(bytes.to_vec()).unwrap()
    };
    NODE_EVENTS.with(|e| e.borrow_mut().push((n as usize, name, gone)));
}

unsafe extern "C" fn tint_resolver(_: *const u8, _: usize, dark: bool) -> u32 {
    if dark { 0xeeeeeeff } else { TINT.with(Cell::get) }
}

fn take_node_events() -> Vec<(usize, String, bool)> {
    NODE_EVENTS.with(|e| std::mem::take(&mut *e.borrow_mut()))
}

#[test]
fn node_value_uses_own_em_color_scheme_currentcolor_container_and_inline_vars() {
    phone();
    nuc_set_color_resolver(Some(tint_resolver));
    TINT.with(|t| t.set(0x112233ff));
    load(
        ":root { --root-only: 8px; } \
         .container { container-type: inline-size; width: 200px; } \
         .dark-card { \
           color-scheme: dark; \
           font-size: 24px; \
           color: #123456; \
           --ink: light-dark(#000000, #ffffff); \
           --em: 2em; \
           --curr: currentcolor; \
           --role: var(--label); \
           --cq: 50cqw; \
         }",
    );
    let root = NLCreate(1.0);
    let container = view_node("container", 1);
    let card = view_node("dark-card", 2);
    unsafe {
        NLAppendChild(container, card);
        NLAppendChild(root, container);
    }
    assert!(set_var(card, "--inline", Some("3em")));

    // Detached/unsolved subtree returns None without restyling it (avoids transitions on detached nodes).
    assert_eq!(node_val(card, "--root-only"), V::None);
    assert_eq!(node_val(card, "--inline"), V::None);

    // After NLSolve, root is a known solved root and container_box is populated (50cqw = 100px).
    unsafe {
        NLSolve(root, 400.0, 400.0);
        NLApplyLayout(root);
    }
    assert_eq!(node_val(card, "--root-only"), V::Number(8.0));
    assert_eq!(node_val(card, "--ink"), V::Color(0xffffffff), "local color-scheme: dark");
    assert_eq!(node_val(card, "--em"), V::Number(48.0), "2 * 24px");
    assert_eq!(node_val(card, "--inline"), V::Number(72.0), "3 * 24px");
    assert_eq!(node_val(card, "--curr"), V::Color(0x123456ff));
    assert_eq!(node_val(card, "--role"), V::Color(0xeeeeeeff), "resolved in local dark scheme");
    assert_eq!(node_val(card, "--cq"), V::Number(100.0));

    // Mutating an inline var under a solved root is readable immediately via ensure_styled before the next NLSolve.
    assert!(set_var(card, "--inline", Some("4em")));
    assert_eq!(node_val(card, "--inline"), V::Number(96.0), "4 * 24px");
    assert_eq!(node_val(std::ptr::null_mut(), "--ink"), V::None);

    nuc_set_color_resolver(None);
    unsafe {
        NLDestroy(card);
        NLDestroy(container);
        NLDestroy(root);
    }
}

#[test]
fn node_watchers_notify_only_on_actual_value_change_and_no_duplicates() {
    phone();
    nuc_set_color_resolver(Some(tint_resolver));
    TINT.with(|t| t.set(0x112233ff));
    nuc_set_node_values_listener(Some(node_listener));
    take_node_events();
    load(
        ".a { \
           --a: #ff0000; \
           --b: 10px; \
           --ink: light-dark(#000000, #ffffff); \
           --vw: 10vw; \
           --role: var(--label); \
           opacity: var(--o, 1); \
         }",
    );
    let root = NLCreate(1.0);
    let n1 = view_node("a", 1);
    let n2 = view_node("a", 2);
    unsafe {
        NLAppendChild(root, n1);
        NLAppendChild(root, n2);
        NLSolve(root, 390.0, 844.0);
        NLApplyLayout(root);
        nuc_node_watch_value(n1, b"--a".as_ptr().cast(), 3);
        nuc_node_watch_value(n1, b"--ink".as_ptr().cast(), 5);
        nuc_node_watch_value(n1, b"--vw".as_ptr().cast(), 4);
        nuc_node_watch_value(n1, b"--role".as_ptr().cast(), 6);
    }
    take_node_events();

    // Unwatched var or unrelated style on n1, and watched var on unwatched n2 -> 0 notifications.
    assert!(set_var(n1, "--b", Some("99px")));
    assert!(set_var(n1, "--o", Some("0.5")));
    assert!(set_var(n2, "--a", Some("#00ff00")));
    unsafe {
        NLSolve(root, 390.0, 844.0);
        NLApplyLayout(root);
    }
    assert!(take_node_events().is_empty());

    // Same computed color in different syntax -> 0 notifications.
    assert!(set_var(n1, "--a", Some("rgb(255, 0, 0)")));
    unsafe {
        NLSolve(root, 390.0, 844.0);
        NLApplyLayout(root);
    }
    assert!(take_node_events().is_empty());

    // Actual change on watched var -> 0 during NLSolve, 1 notification on NLApplyLayout.
    assert!(set_var(n1, "--a", Some("#00ff00")));
    unsafe { NLSolve(root, 390.0, 844.0) };
    assert!(take_node_events().is_empty(), "watchers flush on NLApplyLayout, not mid-NLSolve");
    unsafe { NLApplyLayout(root) };
    assert_eq!(take_node_events(), vec![(n1 as usize, "--a".into(), false)]);

    // Global dark switch updates --ink and --role once each (no duplicate between restyle & values::changed).
    nuc_set_dark(true);
    let dark_events = take_node_events();
    assert_eq!(
        dark_events,
        vec![
            (n1 as usize, "--ink".into(), false),
            (n1 as usize, "--role".into(), false),
        ]
    );
    nuc_set_dark(false);
    take_node_events();

    // Window resize updates --vw only.
    nuc_set_window(500.0, 844.0, 1.0, 0.0, 0.0, 0.0, 0.0);
    assert_eq!(take_node_events(), vec![(n1 as usize, "--vw".into(), false)]);

    // Host tint change (nuc_values_changed) updates --role only.
    TINT.with(|t| t.set(0x445566ff));
    nuc_values_changed();
    assert_eq!(take_node_events(), vec![(n1 as usize, "--role".into(), false)]);

    // Unwatch stops notifications.
    unsafe {
        nuc_node_unwatch_value(n1, b"--a".as_ptr().cast(), 3);
    }
    assert!(set_var(n1, "--a", Some("#0000ff")));
    unsafe {
        NLSolve(root, 500.0, 844.0);
        NLApplyLayout(root);
    }
    assert!(take_node_events().is_empty());

    nuc_set_node_values_listener(None);
    nuc_set_color_resolver(None);
    unsafe {
        NLDestroy(n1);
        NLDestroy(n2);
        NLDestroy(root);
    }
}
