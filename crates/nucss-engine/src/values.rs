//! The values JS reads (docs/JS-VALUES.md): the custom properties of the document root, typed — a
//! color, a number or a length, or the text — and the color scheme.
//!
//! The document root is the web's `document.documentElement` as `getComputedStyle` sees it: a
//! root node with no `className`, which the stylesheet's `:root`, `*` and `@media` rules reach. It
//! is a node of the engine's own (`Engine::doc_root`), in no tree, styled by the same code as
//! every node (`css::restyle`), never painted or animated; NitroUI's own root views have no
//! `className` either, so they get the same values.

use std::cell::Cell;
use std::rc::Rc;

use css_schema::{Component, Style, StyleProp};

use crate::css;
use crate::node::{self, Node};

/// The host's color resolver (`nuc_set_color_resolver`): a `css-paint` color value on the wire,
/// the scheme it is resolved in, `0xRRGGBBAA` out.
pub(crate) type ColorResolver = unsafe extern "C" fn(*const u8, usize, bool) -> u32;

thread_local! {
    static RESOLVER: Cell<Option<ColorResolver>> = const { Cell::new(None) };
    static LISTENER: Cell<Option<unsafe extern "C" fn()>> = const { Cell::new(None) };
}

pub(crate) fn set_color_resolver(r: Option<ColorResolver>) {
    RESOLVER.with(|c| c.set(r));
}

/// A listener is set: only then is anything checked for it.
pub(crate) fn listening() -> bool {
    LISTENER.with(|c| c.get().is_some())
}

pub(crate) fn set_listener(l: Option<unsafe extern "C" fn()>) {
    LISTENER.with(|c| c.set(l));
}

/// Tells JS that the values may have changed: called by the engine's functions after the
/// stylesheet, the environment or the JS variables changed, outside any layout and with no
/// engine borrow held; nothing when no listener is set.
pub(crate) fn changed() {
    if let Some(l) = LISTENER.with(Cell::get) {
        // SAFETY: the listener's contract: callable on this thread.
        unsafe { l() };
    }
}

/// The document root, styled for the current stylesheet, environment and JS variables; `None`
/// before a stylesheet is loaded.
///
/// # Safety
///
/// On the UI thread, outside a layout, with no engine borrow held.
pub(crate) unsafe fn doc_root() -> Option<*mut Node> {
    if !css::has_stylesheet() {
        return None;
    }
    let n = css::document_root();
    // SAFETY: the caller's contract; the node is the engine's and in no tree.
    unsafe { css::restyle(n) };
    Some(n)
}

/// The document root's computed value of the custom property `name`.
///
/// # Safety
///
/// As [`doc_root`].
pub(crate) unsafe fn variable(name: &str) -> Option<Rc<[Component]>> {
    // SAFETY: the caller's contract.
    let n = unsafe { doc_root() }?;
    // SAFETY: as above.
    let vars = &unsafe { node::at(n) }.css.vars;
    vars.get(name).map(Rc::from)
}

/// The color scheme the document root is in: the preference, unless its `color-scheme` allows
/// only one.
///
/// # Safety
///
/// As [`doc_root`].
pub(crate) unsafe fn root_dark() -> bool {
    let preferred = css::dark();
    // SAFETY: the caller's contract.
    let Some(n) = (unsafe { doc_root() }) else {
        return preferred;
    };
    // SAFETY: as above.
    let paint = &unsafe { node::at(n) }.css.paint;
    match paint.iter().find(|(p, _)| *p == StyleProp::ColorScheme) {
        Some((_, css_paint::StyleValue::Keyword(k))) => match css_schema::ViewScheme::from_code(*k) {
            css_schema::ViewScheme::Dark => true,
            css_schema::ViewScheme::Light => false,
            _ => preferred,
        },
        _ => preferred,
    }
}

/// `var(name)` as the value of `prop`, built by the value grammar at the document root.
///
/// # Safety
///
/// As [`doc_root`].
unsafe fn built(name: &str, prop: StyleProp, dark: bool) -> Option<Style> {
    // SAFETY: the caller's contract.
    let n = unsafe { doc_root() }?;
    // SAFETY: as above.
    let vars = unsafe { node::at(n) }.css.vars.clone();
    vars.get(name)?;
    let pending = [Style::Pending {
        prop,
        from: prop.name().unwrap_or_default().to_owned(),
        value: vec![Component::Function(
            "var".into(),
            vec![vec![Component::Ident(name.to_owned())]],
        )],
    }];
    let resolved = css_vars::resolve(&pending, &vars, dark);
    resolved.decls.last().cloned()
}

/// The custom property `name` at the document root as a color, `0xRRGGBBAA` sRGB: a known color
/// here (display-p3 gamut-mapped into sRGB), a role or an expression of one by the host's
/// resolver in the root's scheme. `None`: no such property, not a color, or a role with no
/// resolver.
///
/// # Safety
///
/// As [`doc_root`].
pub(crate) unsafe fn color(name: &str) -> Option<u32> {
    // SAFETY: the caller's contract.
    let dark = unsafe { root_dark() };
    // SAFETY: as above.
    let Some(Style::Color(c)) = (unsafe { built(name, StyleProp::Color, dark) }) else {
        return None;
    };
    let v = css_paint::color_value(&c, &css_paint::ROOT_COLOR);
    if let Some([r, g, b, a]) = css_paint::srgb8_of(&v) {
        return Some(u32::from_be_bytes([r, g, b, a]));
    }
    let resolve = RESOLVER.with(Cell::get)?;
    let mut bytes = Vec::new();
    css_paint::write_style_value(&mut bytes, &v);
    // SAFETY: the resolver's contract: it reads `bytes` during the call.
    Some(unsafe { resolve(bytes.as_ptr(), bytes.len(), dark) })
}

/// The custom property `name` at the document root as a number: a `<number>`, or a `<length>`
/// in points (`rem` and `em` by the root font size, viewport units by the window, `calc()`).
/// `None` for anything else, a percentage among it.
///
/// # Safety
///
/// As [`doc_root`].
pub(crate) unsafe fn number(name: &str) -> Option<f32> {
    // SAFETY: the caller's contract.
    let value = unsafe { variable(name) }?;
    if let [Component::Number(v)] = &value[..] {
        return Some(*v);
    }
    // SAFETY: as above.
    let dark = unsafe { root_dark() };
    // SAFETY: as above.
    let built = unsafe { built(name, StyleProp::Width, dark) }?;
    let lens = css::root_lens();
    let v = match built {
        Style::Width(css_schema::Dimension::Length(l)) => css_values::len(l, &lens),
        Style::Calc(StyleProp::Width, c) => css_values::calc_at(&c, &lens, f32::NAN),
        _ => return None,
    };
    v.is_finite().then_some(v)
}

/// A variable's value as JS gets it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Value {
    /// A color, `0xRRGGBBAA` sRGB.
    Color(u32),
    /// A `<number>`, or a `<length>` in points.
    Number(f32),
    /// Anything else: the computed value as CSS text.
    Text(String),
}

/// The custom property `name` at the document root, typed: a color, then a number or a length,
/// else its text. `None`: it has no value (or no stylesheet is loaded).
///
/// # Safety
///
/// As [`doc_root`].
pub(crate) unsafe fn value(name: &str) -> Option<Value> {
    // SAFETY: the caller's contract.
    let tokens = unsafe { variable(name) }?;
    // SAFETY: as above.
    if let Some(c) = unsafe { color(name) } {
        return Some(Value::Color(c));
    }
    // SAFETY: as above.
    if let Some(n) = unsafe { number(name) } {
        return Some(Value::Number(n));
    }
    Some(Value::Text(Component::css_text(&tokens)))
}

/// A node's custom properties as CSS text, by name: for tests.
///
/// # Safety
///
/// `n` is live, on this thread.
pub(crate) unsafe fn properties_of(n: *mut Node) -> Vec<(String, String)> {
    // SAFETY: the caller's contract.
    unsafe { node::at(n) }
        .css
        .vars
        .iter()
        .map(|(k, v)| (k.to_owned(), Component::css_text(v)))
        .collect()
}
