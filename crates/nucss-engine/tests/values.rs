//! The values JS reads (`nuc_root_value`, docs/JS-VALUES.md): the document root's custom
//! properties, typed, through the C API.

use std::cell::{Cell, RefCell};
use std::path::Path;

use css_paint::StyleValue;
use css_schema::ColorRole;
use nucss_engine::css_ffi::*;
use nucss_engine::ffi::*;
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
    let mut gallery = std::fs::read_to_string(root_dir.join("packages/core/base.css")).unwrap();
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
