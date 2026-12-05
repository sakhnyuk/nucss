//! Colors the core computes from the stylesheet's: display-p3 colors, and
//! `color-mix()` and relative colors of a role or `currentcolor`. `currentcolor` is the node's
//! computed color; an expression whose colors are all known is computed here, one of a role
//! goes to the host as `Mix` or `From`, and one of a color per appearance becomes a color set of
//! such expressions — so a theme switch never waits for the core.

use std::sync::Arc;

use css_compiler::color::{self as lib, Channels};
use css_schema::{self as schema, ColorExpr, ColorSpace};

use crate::value::{APPEARANCES, ColorFrom, ColorMix, ColorSet, HostColor, StyleValue};

/// The computed value of a color: `current` is the node's `color` (for `color` itself, the
/// inherited one).
pub(crate) fn resolve(c: &schema::Color, current: &StyleValue) -> StyleValue {
    match c {
        schema::Color::Rgba { r, g, b, a } => StyleValue::Rgba {
            r: *r,
            g: *g,
            b: *b,
            a: *a,
        },
        schema::Color::Role(r) => StyleValue::ColorRole(*r),
        schema::Color::P3 { r, g, b, a } => StyleValue::P3(p3(*r, *g, *b, *a)),
        schema::Color::Current => current.clone(),
        schema::Color::Expr(e) => match current {
            // A color per appearance: the expression of each.
            StyleValue::ColorSet(set) if reads_current(e) => {
                let colors: [HostColor; APPEARANCES] =
                    std::array::from_fn(|i| expr(e, Some(&set.0[i])));
                let set = ColorSet::new(colors);
                match set.uniform() {
                    Some(c) => StyleValue::from_color(c),
                    None => StyleValue::ColorSet(set),
                }
            }
            cur => StyleValue::from_color(expr(e, cur.as_color().as_ref())),
        },
    }
}

/// Whether a color needs the node's computed color: `currentcolor`, or an expression (whose
/// operands may read it).
pub(crate) fn waits_for_color(c: &schema::Color) -> bool {
    matches!(c, schema::Color::Current | schema::Color::Expr(_))
}

fn p3(r: u16, g: u16, b: u16, a: u16) -> [f32; 4] {
    [r, g, b, a].map(|v| f32::from(v) / 65535.0)
}

fn reads_current(e: &ColorExpr) -> bool {
    let leaf = |c: &schema::Color| match c {
        schema::Color::Current => true,
        schema::Color::Expr(e) => reads_current(e),
        _ => false,
    };
    match e {
        ColorExpr::Mix { a, b, .. } => leaf(a) || leaf(b),
        ColorExpr::From { origin, .. } => leaf(origin),
    }
}

/// A color of the stylesheet as a host color; `currentcolor` is `current` (black when the node's
/// color is unknown here, which the cascade never leaves it).
fn leaf(c: &schema::Color, current: Option<&HostColor>) -> HostColor {
    match c {
        schema::Color::Rgba { r, g, b, a } => HostColor::Rgba {
            r: *r,
            g: *g,
            b: *b,
            a: *a,
        },
        schema::Color::Role(r) => HostColor::Role(*r),
        schema::Color::P3 { r, g, b, a } => HostColor::P3(p3(*r, *g, *b, *a)),
        schema::Color::Current => current.cloned().unwrap_or(HostColor::Rgba {
            r: 0,
            g: 0,
            b: 0,
            a: 255,
        }),
        schema::Color::Expr(e) => expr(e, current),
    }
}

/// The channels of a color the core knows: sRGB or display-p3.
fn known(c: &HostColor) -> Option<(ColorSpace, Channels)> {
    match *c {
        HostColor::Rgba { r, g, b, a } => Some((ColorSpace::Srgb, lib::srgb8(r, g, b, a))),
        HostColor::P3(v) => Some((ColorSpace::DisplayP3, lib::p3(v.map(f64::from)))),
        _ => None,
    }
}

/// A computed color on the wire: sRGB when it fits, else display-p3.
fn wire(space: ColorSpace, ch: Channels) -> HostColor {
    match lib::to_wire(space, ch) {
        lib::Wire::Rgba([r, g, b, a]) => HostColor::Rgba { r, g, b, a },
        lib::Wire::P3(v) => HostColor::P3(v.map(|x| x as f32)),
    }
}

/// An expression with `currentcolor` as `current`: computed when every color in it is known,
/// else the host's.
fn expr(e: &ColorExpr, current: Option<&HostColor>) -> HostColor {
    match e {
        ColorExpr::Mix {
            space,
            hue,
            a,
            pa,
            b,
            pb,
        } => {
            let (a, b) = (leaf(a, current), leaf(b, current));
            // The grammar checked the shares: they don't add up to 0.
            let (share, alpha) =
                ColorExpr::shares(pa.map(|n| n.0), pb.map(|n| n.0)).unwrap_or((0.5, 1.0));
            match (known(&a), known(&b)) {
                (Some(ka), Some(kb)) => wire(
                    *space,
                    lib::mix(*space, *hue, ka, kb, f64::from(share), f64::from(alpha)),
                ),
                _ => HostColor::Mix(Arc::new(ColorMix {
                    space: *space,
                    hue: *hue,
                    share,
                    alpha,
                    a,
                    b,
                })),
            }
        }
        ColorExpr::From {
            model,
            origin,
            channels,
        } => {
            let origin = leaf(origin, current);
            match known(&origin).and_then(|o| lib::relative(*model, o, channels)) {
                Some((space, ch)) => wire(space, ch),
                None => HostColor::From(Arc::new(ColorFrom {
                    model: *model,
                    origin,
                    channels: channels.clone(),
                })),
            }
        }
    }
}

/// `b` mixed into `a` by `share` in `space` (a gradient's color hint): computed when both
/// are known, else the host's `Mix`.
pub(crate) fn mix(
    space: ColorSpace,
    hue: schema::HueMethod,
    a: &HostColor,
    b: &HostColor,
    share: f32,
) -> HostColor {
    match (known(a), known(b)) {
        (Some(ka), Some(kb)) => wire(space, lib::mix(space, hue, ka, kb, f64::from(share), 1.0)),
        _ => HostColor::Mix(Arc::new(ColorMix {
            space,
            hue,
            share,
            alpha: 1.0,
            a: a.clone(),
            b: b.clone(),
        })),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use css_schema::{ColorRole, HueMethod, Num};

    fn mix_with(a: schema::Color, b: schema::Color) -> schema::Color {
        schema::Color::Expr(Box::new(ColorExpr::Mix {
            space: ColorSpace::Srgb,
            hue: HueMethod::Shorter,
            a,
            pa: Some(Num(50.0)),
            b,
            pb: None,
        }))
    }

    #[test]
    fn a_mix_of_known_colors_is_computed_and_one_of_a_role_goes_to_the_host() {
        let red = schema::Color::rgb(255, 0, 0);
        let white = schema::Color::rgb(255, 255, 255);
        let v = resolve(&mix_with(red.clone(), white), &StyleValue::Null);
        assert_eq!(
            v,
            StyleValue::Rgba {
                r: 255,
                g: 128,
                b: 128,
                a: 255
            }
        );
        let v = resolve(
            &mix_with(red.clone(), schema::Color::Role(ColorRole::Accent)),
            &StyleValue::Null,
        );
        assert!(
            matches!(v, StyleValue::Mix(m) if m.share == 0.5 && m.b == HostColor::Role(ColorRole::Accent))
        );
        // `currentcolor` is the node's color; a color per appearance makes a set of mixes.
        let current = StyleValue::ColorSet(ColorSet::of([
            schema::Color::rgb(0, 0, 0),
            schema::Color::rgb(0, 0, 0),
            schema::Color::rgb(0, 0, 0),
            schema::Color::rgb(255, 255, 255),
            schema::Color::rgb(255, 255, 255),
            schema::Color::rgb(255, 255, 255),
        ]));
        let v = resolve(&mix_with(schema::Color::Current, red), &current);
        let StyleValue::ColorSet(set) = v else {
            panic!("{v:?}")
        };
        assert_eq!(
            set.0[0],
            HostColor::Rgba {
                r: 128,
                g: 0,
                b: 0,
                a: 255
            }
        );
        assert_eq!(
            set.0[3],
            HostColor::Rgba {
                r: 255,
                g: 128,
                b: 128,
                a: 255
            }
        );
    }
}
