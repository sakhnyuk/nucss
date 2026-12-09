//! The visual half of a node's computed style, as the engine computes and encodes it for the Swift
//! and Kotlin painters: colors, borders, radii, shadows, filters, transforms, backgrounds, clip paths,
//! outlines, the text styles.
//!
//! Per node, parent before child:
//!
//! 1. [`compute`] (before layout) or [`compute_in_box`] (with the node's boxes): its visual
//!    styles — only what its CSS declares, or what an ancestor's declaration hands down — and
//!    the [`Inherited`] values for its children.
//! 2. [`diff`] against what the host has, [`encode`] the changes ([`wire`] documents the
//!    bytes).
//!
//! The declarations are `css_schema::Style` values as `css-vars` leaves them: the node's
//! final declarations in cascade order, `var()` substituted, `Wide(p, Inherit)` left only on
//! properties that don't inherit and `Wide(p, Initial)` only on ones that do.

mod colors;
mod paint;
mod style;
pub mod value;
pub mod wire;

#[cfg(test)]
mod tests;

use css_schema::{Style as Decl, StyleProp};

pub use paint::{Geom, Paint};
pub use style::{
    Inherited, NodeKind, PaintEnv, ROOT_COLOR, RUN, RadiiSpec, decl_affects_paint, radii_spec,
    used_dark,
};
pub use value::{RunSpan, Runs, StyleValue};
pub use wire::{DecodeError, decode, encode, encode_into, write_style_value};

/// A node's computed visual styles and its children's inherited values, before layout: the
/// values that need the node's boxes (see [`compute_in_box`]) are left out.
///
/// The styles are those `kind` takes, sorted by property code, each once, none `Null`. A
/// property inherited from an ancestor's declaration is there when `kind` takes it (a text
/// gets its inherited `color` and text styles; a box takes neither, its `currentcolor` is
/// resolved into the colors that read it).
pub fn compute(
    kind: NodeKind,
    decls: &[Decl],
    parent: &Inherited,
    env: &PaintEnv,
) -> (Vec<(StyleProp, StyleValue)>, Inherited) {
    style::compute_visual(kind, decls, parent, env, None)
}

/// [`compute`] with the node's boxes after layout (run again after each layout that moves them):
/// also the used radii, `background-image` and `mask-image` layers (a `background-color`
/// clipped to another box than the border box becomes the bottom layer), `clip-path`,
/// transforms with a percentage or an origin, `transform-style: preserve-3d` under a clipping
/// `overflow`, and a `text-indent` in percent.
pub fn compute_in_box(
    kind: NodeKind,
    decls: &[Decl],
    parent: &Inherited,
    env: &PaintEnv,
    paint: &Paint<'_>,
) -> (Vec<(StyleProp, StyleValue)>, Inherited) {
    style::compute_visual(kind, decls, parent, env, Some(paint))
}

/// The used radii of a box of `size` (pt), for the corners the declarations set, in the order
/// top-left, top-right, bottom-right, bottom-left: percentages of the width (horizontal) and
/// height (vertical), scaled down together when two on a side overlap (CSS Backgrounds 3
/// §5.5), a `Number` for a circular corner and a `Pair` for an elliptical one. `None` for a
/// corner nothing declares. What [`compute_in_box`] gives for them, without the rest: what to run
/// when only a node's size changed.
pub fn radii_for_size(
    decls: &[Decl],
    parent: &Inherited,
    env: &PaintEnv,
    size: (f32, f32),
) -> [(StyleProp, Option<StyleValue>); 4] {
    style::radii_for_size(decls, parent, env, size)
}

/// Merges pre-computed corner `radii` into `before` (replacing any existing radius records and
/// preserving ascending `StyleProp::code` order).
pub fn merge_radii(
    before: &[(StyleProp, StyleValue)],
    mut radii: [(StyleProp, Option<StyleValue>); 4],
) -> Vec<(StyleProp, StyleValue)> {
    let mut out: Vec<(StyleProp, StyleValue)> = Vec::with_capacity(before.len() + 4);
    let mut ri = 0;
    for (p, v) in before {
        if p.is_radius() {
            continue;
        }
        while ri < radii.len() && radii[ri].0.code() < p.code() {
            if let Some(rv) = radii[ri].1.take() {
                out.push((radii[ri].0, rv));
            }
            ri += 1;
        }
        out.push((*p, v.clone()));
    }
    for (p, rv) in &mut radii[ri..] {
        if let Some(rv) = rv.take() {
            out.push((*p, rv));
        }
    }
    out
}

/// [`compute_in_box`] for a node whose declarations need only its size ([`BoxNeeds::Radii`]):
/// `before`, its [`compute`] result, with the used radii of a box of `size` put in. The same
/// list as `compute_in_box`, without computing everything else again (CSS Backgrounds 3 §5.5:
/// only the radii follow the size).
pub fn with_radii_for_size(
    before: &[(StyleProp, StyleValue)],
    decls: &[Decl],
    parent: &Inherited,
    env: &PaintEnv,
    size: (f32, f32),
) -> Vec<(StyleProp, StyleValue)> {
    merge_radii(before, radii_for_size(decls, parent, env, size))
}

/// What a node's visual styles need of its boxes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoxNeeds {
    /// Nothing: [`compute`] gives everything.
    Nothing,
    /// Only the size, for radii: when the size changes, [`radii_for_size`].
    Radii,
    /// More (layers, a clip path, transforms, an indent): when the boxes change,
    /// [`compute_in_box`].
    All,
}

/// What a node's visual declarations need of its boxes.
pub fn box_needs(decls: &[Decl]) -> BoxNeeds {
    let mut out = BoxNeeds::Nothing;
    for d in decls {
        let p = d.prop();
        if p.follows_frame() {
            if !p.is_radius() {
                return BoxNeeds::All;
            }
            out = BoxNeeds::Radii;
        }
    }
    out
}

/// The changes from `old` to `new`, both sorted by property code with each property once (as
/// [`compute`] gives them): each property whose value differs with its new value, and each
/// property `new` doesn't have with `Null` (back to the platform's default). Sorted by code.
pub fn diff(
    old: &[(StyleProp, StyleValue)],
    new: &[(StyleProp, StyleValue)],
) -> Vec<(StyleProp, StyleValue)> {
    let mut out = Vec::new();
    let (mut i, mut j) = (0, 0);
    while i < old.len() || j < new.len() {
        match (old.get(i), new.get(j)) {
            (Some((p, a)), Some((q, b))) if p == q => {
                if a != b {
                    out.push((*q, b.clone()));
                }
                i += 1;
                j += 1;
            }
            (Some((p, _)), Some((q, _))) if p.code() < q.code() => {
                out.push((*p, StyleValue::Null));
                i += 1;
            }
            (Some((p, _)), None) => {
                out.push((*p, StyleValue::Null));
                i += 1;
            }
            (_, Some((q, b))) => {
                out.push((*q, b.clone()));
                j += 1;
            }
            (None, None) => break,
        }
    }
    out
}

/// Whether a style changes a text's measured size: the text
/// is measured again when one changes. `font-size`, `font-weight`, `font-family`,
/// `line-height`, `letter-spacing`, `line-clamp`, `text-transform` and the other font and
/// wrapping styles; also `appearance` (a control the author draws has no native padding).
pub fn affects_text_size(p: StyleProp) -> bool {
    p.affects_size()
}

/// The computed value of a color, as a node's painted color is computed: `current` is its
/// `currentcolor` ([`ROOT_COLOR`] at a root).
pub fn color_value(c: &css_schema::Color, current: &StyleValue) -> StyleValue {
    colors::resolve(c, current)
}

/// A color the engine knows without the host — sRGB 8-bit, or display-p3 gamut-mapped into sRGB
/// (CSS Color 4 §13.2) — as `[r, g, b, a]`; `None` for one only the host can resolve (a role, an
/// expression of one, a color per appearance).
pub fn srgb8_of(v: &StyleValue) -> Option<[u8; 4]> {
    use css_compiler::color as lib;
    match v {
        StyleValue::Rgba { r, g, b, a } => Some([*r, *g, *b, *a]),
        StyleValue::P3([r, g, b, a]) => {
            let xyz = lib::to_xyz(css_schema::ColorSpace::DisplayP3, [*r, *g, *b].map(f64::from));
            let c = lib::gamut_map(xyz, css_schema::ColorSpace::Srgb);
            let u8_of = |v: f64| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
            Some([u8_of(c[0]), u8_of(c[1]), u8_of(c[2]), u8_of(f64::from(*a))])
        }
        _ => None,
    }
}
