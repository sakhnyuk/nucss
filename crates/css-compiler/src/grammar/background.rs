//! Backgrounds (CSS Backgrounds 3, CSS Images 3 and 4): layers of
//! `url()`, `image-set()` and every gradient, their sizes, positions, repetitions, boxes, blend
//! modes and attachments, and the `background` shorthand.

use css_schema::{
    BgAttachment, BgBox, BgPosition, BgRepeat, BgSize, BlendMode, Color, ColorSpace, Dimension,
    Gradient, GradientKind, HueMethod, Image, Length, LengthPercentage, LinearDir, PositionAxis,
    RadialSize, StopItem, StopPos, Style,
};

use crate::grammar::Problem;
use crate::grammar::value::{self, T, Tok};
use crate::suggest::did_you_mean;

/// The most layers one value may have.
pub(crate) const MAX_LAYERS: usize = 255;

fn whole(ts: &[T], msg: impl Into<String>) -> Problem {
    let (at, end) = match (ts.first(), ts.last()) {
        (Some(a), Some(b)) => (a.at, b.at + b.len),
        _ => (0, 1),
    };
    Problem::new(at, end.saturating_sub(at).max(1), msg)
}

/// The layers of a list value, split at its commas.
pub(crate) fn layers<'a>(ts: &'a [T], what: &str) -> Result<Vec<&'a [T]>, Problem> {
    let parts: Vec<&'a [T]> = ts.split(|t| t.tok == Tok::Comma).collect();
    if let Some(empty) = parts.iter().position(|p| p.is_empty()) {
        let at = ts
            .iter()
            .filter(|t| t.tok == Tok::Comma)
            .nth(empty.saturating_sub(1));
        return Err(at.map_or_else(
            || Problem::new(0, 1, format!("`{what}` needs a value")),
            |t| t.problem(format!("a layer of `{what}` needs a value")),
        ));
    }
    if parts.len() > MAX_LAYERS {
        return Err(whole(
            ts,
            format!("`{what}` takes at most {MAX_LAYERS} layers"),
        ));
    }
    Ok(parts)
}

fn one<'a>(ts: &'a [T], what: &str) -> Result<&'a T, Problem> {
    match ts {
        [t] => Ok(t),
        [_, extra, ..] => Err(extra.problem(format!("a layer of `{what}` takes one value"))),
        [] => Err(Problem::new(0, 1, format!("`{what}` needs a value"))),
    }
}

fn no_calc(t: &T) -> Problem {
    t.problem("`calc()` in a background value isn't supported yet")
        .help("an offset from the far edge is `right 10px` (`calc(100% - 10px)`)")
}

fn lp(t: &T) -> Result<LengthPercentage, Problem> {
    value::length_percentage(t)?.map_err(|_| no_calc(t))
}

/// `background-image`, `mask-image`: `none`, `url()`, `image-set()` or a gradient.
pub(crate) fn image(t: &T) -> Result<Image, Problem> {
    const HELP: &str = "a layer is `none`, `url(\"img/a.png\")`, `image-set(\"a.png\" 1x, \"a@2x.png\" 2x)` or a gradient: `linear-gradient(#0a84ff, #5e5ce6)`";
    match &t.tok {
        Tok::Ident(i) if i.eq_ignore_ascii_case("none") => Ok(Image::None),
        Tok::Func(f, args) => match f.as_str() {
            "url" => Ok(Image::Url(url(t, args)?)),
            "image-set" | "-webkit-image-set" => image_set(t, args),
            "linear-gradient"
            | "radial-gradient"
            | "conic-gradient"
            | "repeating-linear-gradient"
            | "repeating-radial-gradient"
            | "repeating-conic-gradient" => Ok(Image::Gradient(Box::new(gradient(t, f, args)?))),
            "image" | "cross-fade" | "element" | "paint" => {
                Err(t.problem(format!("`{f}()` isn't supported yet")).help(HELP))
            }
            _ => Err(t
                .problem(format!("`{f}()` is not an image"))
                .maybe_help(did_you_mean(
                    f,
                    [
                        "linear-gradient",
                        "radial-gradient",
                        "conic-gradient",
                        "url",
                        "image-set",
                    ],
                ))),
        },
        _ => Err(t.problem("expected an image").help(HELP)),
    }
}

/// A `url()` of an image. Every URL is CSS; an image drawn here is a file of the app or a `data:` URL of an SVG, PNG,
/// JPEG or WebP (shipped as a file), so another `data:` URL, another site's image and an empty `url()` are CSS
/// nucss doesn't support (a warning, the declaration dropped).
fn url(t: &T, args: &[Vec<T>]) -> Result<String, Problem> {
    const FILE: &str = "name a file next to the stylesheet: `url(\"img/hero.png\")`";
    match args {
        [a] => match a.as_slice() {
            [
                T {
                    tok: Tok::Str(s), ..
                },
            ] => {
                let s = s.trim();
                if s.is_empty() {
                    return Err(t.problem("an empty `url()` isn't supported yet: it names no image").help(FILE));
                }
                // A `data:` URL of an SVG, PNG, JPEG or WebP is shipped as a file by the bundler plugin.
                let lower = s.to_ascii_lowercase();
                let shipped = ["image/svg+xml", "image/png", "image/jpeg", "image/jpg", "image/webp"]
                    .iter()
                    .any(|m| lower.strip_prefix("data:").and_then(|r| r.strip_prefix(m)).is_some_and(|r| r.starts_with([',', ';'])));
                if lower.starts_with("data:") {
                    if shipped {
                        return Ok(s.to_owned());
                    }
                    return Err(t
                        .problem("an image in a `data:` URL of this type isn't supported yet: SVG, PNG, JPEG and WebP are")
                        .help(FILE));
                }
                if s.starts_with('#') {
                    return Err(t
                        .problem("an image that is an element of the document (`url(#id)`) isn't supported yet")
                        .help(FILE));
                }
                if s.contains("://") || s.starts_with("//") {
                    return Err(t
                        .problem("an image from another site isn't supported yet: an image is a file of the app")
                        .help(FILE));
                }
                Ok(s.to_owned())
            }
            _ => Err(t.problem("`url()` names a file: `url(\"img/hero.png\")`")),
        },
        _ => Err(t.problem("`url()` names a file: `url(\"img/hero.png\")`")),
    }
}

/// `image-set("a.png" 1x, "a@2x.png" 2x)`: files (strings or `url()`) and their resolutions.
fn image_set(t: &T, args: &[Vec<T>]) -> Result<Image, Problem> {
    const HELP: &str = "`image-set(\"a.png\" 1x, \"a@2x.png\" 2x)`";
    if args.is_empty() || args.len() > 16 {
        return Err(t
            .problem("`image-set()` takes one to 16 candidates")
            .help(HELP));
    }
    let mut out: Vec<(String, f32)> = Vec::new();
    for a in args {
        let (mut file, mut res) = (None, None);
        for p in a {
            match &p.tok {
                Tok::Str(s) if file.is_none() && !s.trim().is_empty() => {
                    file = Some(s.trim().to_owned());
                }
                Tok::Func(f, inner) if f == "url" && file.is_none() => {
                    file = Some(url(p, inner)?);
                }
                Tok::Dim(v, u) if res.is_none() => {
                    let x = match u.as_str() {
                        "x" | "dppx" => *v,
                        "dpi" => v / 96.0,
                        "dpcm" => v * 2.54 / 96.0,
                        _ => return Err(p.problem("a resolution is `1x`, `2x`, `3x`").help(HELP)),
                    };
                    if x.is_nan() || x <= 0.0 {
                        return Err(p.problem("a resolution is more than 0"));
                    }
                    res = Some(x);
                }
                // `type("image/webp")`: every listed type is one the app was built with.
                Tok::Func(f, _) if f == "type" => {}
                _ => return Err(p.problem("expected a file and its resolution").help(HELP)),
            }
        }
        let Some(file) = file else {
            return Err(whole(a, "a candidate of `image-set()` names a file").help(HELP));
        };
        let res = res.unwrap_or(1.0);
        if out.iter().any(|(_, x)| *x == res) {
            return Err(whole(
                a,
                "two candidates of `image-set()` have one resolution",
            ));
        }
        out.push((file, res));
    }
    Ok(Image::Set(out))
}

/// An interpolation method and the head's other tokens.
type Head<'a> = (Option<(ColorSpace, HueMethod)>, Vec<&'a T>);

/// A gradient's interpolation method, out of a head's tokens: `in <space> [<method> hue]?`.
fn take_interpolation<'a>(ts: &'a [T], whole_t: &T) -> Result<Head<'a>, Problem> {
    let Some(i) = ts.iter().position(|t| t.ident() == Some("in")) else {
        return Ok((None, ts.iter().collect()));
    };
    let n = if ts.get(i + 3).and_then(T::ident) == Some("hue") {
        4
    } else {
        2
    };
    let group = ts.get(i..i + n).unwrap_or(&ts[i..]);
    let m = value::interpolation(group, whole_t)?;
    let rest = ts[..i]
        .iter()
        .chain(ts.get(i + n..).unwrap_or(&[]))
        .collect();
    Ok((Some(m), rest))
}

fn gradient(t: &T, name: &str, args: &[Vec<T>]) -> Result<Gradient, Problem> {
    let repeating = name.starts_with("repeating-");
    let base = name.trim_start_matches("repeating-");
    let help = match base {
        "linear-gradient" => "`linear-gradient(to right, #0a84ff, #5e5ce6 80%)`",
        "radial-gradient" => "`radial-gradient(circle at top, #fff, #0000 70%)`",
        _ => "`conic-gradient(from 90deg at 50% 50%, red, yellow, red)`",
    };
    // The first argument is the gradient's own unless it starts with a color.
    let has_head = args
        .first()
        .and_then(|a| a.first())
        .is_some_and(|f| value::color(f).is_err());
    let (head, stops) = match (has_head, args) {
        (true, [h, rest @ ..]) => (h.as_slice(), rest),
        _ => (&[][..], args),
    };
    let (method, rest) = take_interpolation(head, t).map_err(|p| p.help(help))?;
    let conic = base == "conic-gradient";
    let kind = match base {
        "linear-gradient" => GradientKind::Linear(linear_dir(&rest, t).map_err(|p| p.help(help))?),
        "radial-gradient" => radial(&rest, t).map_err(|p| p.help(help))?,
        _ => conic_head(&rest, t).map_err(|p| p.help(help))?,
    };
    let (items, legacy) = stop_list(stops, conic, t).map_err(|p| p.help(help))?;
    let (space, hue) = method.unwrap_or(if legacy {
        (ColorSpace::Srgb, HueMethod::Shorter)
    } else {
        (ColorSpace::Oklab, HueMethod::Shorter)
    });
    Ok(Gradient {
        kind,
        repeating,
        space,
        hue,
        stops: items,
    })
}

fn linear_dir(ts: &[&T], t: &T) -> Result<LinearDir, Problem> {
    let side = |w: &T| match w.ident() {
        Some("left") => Some((-1i8, 0i8)),
        Some("right") => Some((1, 0)),
        Some("top") => Some((0, -1)),
        Some("bottom") => Some((0, 1)),
        _ => None,
    };
    match ts {
        [] => Ok(LinearDir::Angle(180.0)),
        [a] => value::angle_deg(a)
            .map(LinearDir::Angle)
            .map_err(|_| a.problem("a direction is an angle or `to <side>`")),
        [to, s] if to.ident() == Some("to") => match side(s) {
            Some((x, y)) => Ok(LinearDir::Angle(match (x, y) {
                (0, -1) => 0.0,
                (1, 0) => 90.0,
                (0, 1) => 180.0,
                _ => 270.0,
            })),
            None => Err(s.problem("a side is `top`, `right`, `bottom` or `left`")),
        },
        [to, a, b] if to.ident() == Some("to") => match (side(a), side(b)) {
            (Some((ax, ay)), Some((bx, by))) if (ax == 0) != (bx == 0) => Ok(LinearDir::Corner {
                x: ax + bx,
                y: ay + by,
            }),
            _ => Err(a.problem("a corner is a vertical and a horizontal side: `to top right`")),
        },
        [first, ..] => Err(first.problem("a direction is an angle or `to <side>`")),
    }
    .map_err(|p: Problem| {
        if ts.is_empty() {
            t.problem(p.message)
        } else {
            p
        }
    })
}

fn position_of(ts: &[&T], what: &str) -> Result<BgPosition, Problem> {
    let owned: Vec<T> = ts.iter().map(|t| (*t).clone()).collect();
    position(&owned)
        .map_err(|p| p.help(format!("{what}: `at center`, `at top left`, `at 30% 70%`")))
}

fn radial(ts: &[&T], t: &T) -> Result<GradientKind, Problem> {
    let (shape_ts, at) = match ts.iter().position(|x| x.ident() == Some("at")) {
        Some(i) => (&ts[..i], Some(position_of(&ts[i + 1..], "a center")?)),
        None => (ts, None),
    };
    let (mut circle, mut extent, mut sizes) = (None, None, Vec::new());
    for x in shape_ts {
        match x.ident() {
            Some("circle") if circle.is_none() => circle = Some(true),
            Some("ellipse") if circle.is_none() => circle = Some(false),
            Some(k @ ("closest-side" | "farthest-side" | "closest-corner" | "farthest-corner"))
                if extent.is_none() && sizes.is_empty() =>
            {
                extent = Some(match k {
                    "closest-side" => RadialSize::ClosestSide,
                    "farthest-side" => RadialSize::FarthestSide,
                    "closest-corner" => RadialSize::ClosestCorner,
                    _ => RadialSize::FarthestCorner,
                });
            }
            _ if extent.is_none() && sizes.len() < 2 => {
                let v = lp(x).map_err(|_| {
                    x.problem("a radial gradient's shape is `circle` or `ellipse`, its size an extent keyword or lengths")
                })?;
                let negative = match v {
                    LengthPercentage::Length(l) => l.value < 0.0,
                    LengthPercentage::Percent(p) => p < 0.0,
                };
                if negative {
                    return Err(x.problem("a radius can't be negative"));
                }
                sizes.push((x, v));
            }
            _ => return Err(x.problem("this is not part of a radial gradient's shape")),
        }
    }
    let size = match (circle, extent, sizes.as_slice()) {
        (_, Some(e), _) => e,
        (Some(false), None, [_]) => {
            return Err(t.problem("an ellipse takes two radii"));
        }
        (None | Some(true), None, [(x, v)]) => match v {
            LengthPercentage::Length(l) => RadialSize::Circle(*l),
            LengthPercentage::Percent(_) => {
                return Err(x.problem("a circle's radius is a length, not a percentage"));
            }
        },
        (Some(true), None, [_, extra]) => {
            return Err(extra.0.problem("a circle takes one radius"));
        }
        (_, None, [(_, a), (_, b)]) => RadialSize::Ellipse(*a, *b),
        (_, None, _) => RadialSize::FarthestCorner,
    };
    let circle = circle.unwrap_or(matches!(size, RadialSize::Circle(_)));
    Ok(GradientKind::Radial {
        circle,
        size,
        at: at.unwrap_or(BgPosition::CENTER),
    })
}

fn conic_head(ts: &[&T], _t: &T) -> Result<GradientKind, Problem> {
    let (mut from, mut at) = (0.0, BgPosition::CENTER);
    let mut i = 0;
    while i < ts.len() {
        match ts[i].ident() {
            Some("from") => {
                let a = ts
                    .get(i + 1)
                    .ok_or_else(|| ts[i].problem("`from` takes an angle"))?;
                from = value::angle_deg(a).map_err(|_| a.problem("`from` takes an angle"))?;
                i += 2;
            }
            Some("at") => {
                let end = ts[i + 1..]
                    .iter()
                    .position(|x| x.ident() == Some("from"))
                    .map_or(ts.len(), |j| i + 1 + j);
                at = position_of(&ts[i + 1..end], "a center")?;
                i = end;
            }
            _ => {
                return Err(
                    ts[i].problem("a conic gradient takes `from <angle>` and `at <position>`")
                );
            }
        }
    }
    Ok(GradientKind::Conic { from, at })
}

fn stop_pos(t: &T, conic: bool) -> Result<StopPos, Problem> {
    let t = &*value::folded(t);
    match &t.tok {
        Tok::Pct(p) => Ok(StopPos::Percent(*p)),
        Tok::Number(n) if *n == 0.0 => Ok(if conic {
            StopPos::Angle(0.0)
        } else {
            StopPos::Length(Length::px(0.0))
        }),
        Tok::Func(f, _) if value::is_calc(f) => Err(no_calc(t)),
        _ if conic => value::angle_deg(t)
            .map(StopPos::Angle)
            .map_err(|_| t.problem("a stop of a conic gradient is at an angle or a percentage")),
        _ => value::length(t)
            .map(StopPos::Length)
            .map_err(|_| t.problem("a stop is at a length or a percentage")),
    }
}

/// The color stops and hints; whether every color is of a legacy syntax.
fn stop_list(args: &[Vec<T>], conic: bool, t: &T) -> Result<(Vec<StopItem>, bool), Problem> {
    let mut out: Vec<StopItem> = Vec::new();
    let mut legacy = true;
    let mut colors: Vec<(&T, Color)> = Vec::new();
    let mut positions: Vec<&T> = Vec::new();
    for (i, a) in args.iter().enumerate() {
        colors.clear();
        positions.clear();
        for x in a {
            match value::color(x) {
                Ok(color) => colors.push((x, color)),
                Err(_) => positions.push(x),
            }
        }
        match (colors.as_slice(), positions.as_slice()) {
            ([], [p]) => {
                // A hint sits between two color stops.
                let last = i + 1 == args.len();
                if i == 0 || last || matches!(out.last(), Some(StopItem::Hint(_))) {
                    return Err(p.problem("a color hint goes between two color stops"));
                }
                out.push(StopItem::Hint(stop_pos(p, conic)?));
            }
            ([(c, color)], ps) if ps.len() <= 2 => {
                legacy &= value::is_legacy(c);
                if ps.is_empty() {
                    out.push(StopItem::Color {
                        color: color.clone(),
                        at: None,
                    });
                }
                for p in ps {
                    out.push(StopItem::Color {
                        color: color.clone(),
                        at: Some(stop_pos(p, conic)?),
                    });
                }
            }
            ([], []) => return Err(t.problem("a stop needs a color")),
            ([], [first, ..]) => {
                return Err(first.problem("a color stop is a color and up to two positions"));
            }
            (_, ps) if ps.len() > 2 => {
                return Err(ps[2].problem("a color stop takes up to two positions"));
            }
            (cs, _) => return Err(cs[1].0.problem("a color stop takes one color")),
        }
    }
    let colors = out
        .iter()
        .filter(|s| matches!(s, StopItem::Color { .. }))
        .count();
    if colors < 2 {
        return Err(t.problem("a gradient takes at least two color stops"));
    }
    if out.len() > Gradient::MAX_STOPS {
        return Err(t.problem(format!(
            "a gradient takes at most {} stops",
            Gradient::MAX_STOPS
        )));
    }
    Ok((out, legacy))
}

/// One part of a position: a keyword or an offset.
#[derive(Clone, Copy)]
enum Part<'a> {
    Kw(&'a T, &'a str),
    Lp(&'a T, LengthPercentage),
}

fn part(t: &T) -> Result<Part<'_>, Problem> {
    match t.ident() {
        Some(k @ ("left" | "right" | "top" | "bottom" | "center")) => Ok(Part::Kw(t, k)),
        Some(other) => Err(t
            .problem(format!("`{other}` is not part of a position"))
            .maybe_help(did_you_mean(
                other,
                ["left", "right", "top", "bottom", "center"],
            ))),
        None => Ok(Part::Lp(t, lp(t)?)),
    }
}

fn horizontal(k: &str) -> bool {
    matches!(k, "left" | "right")
}

fn vertical(k: &str) -> bool {
    matches!(k, "top" | "bottom")
}

/// An axis by its keyword and offset: `right 10px` is 10px from the right edge.
fn axis(k: &str, offset: Option<LengthPercentage>) -> PositionAxis {
    let offset = offset.unwrap_or(LengthPercentage::Percent(0.0));
    match k {
        "center" => PositionAxis::CENTER,
        "right" | "bottom" => PositionAxis {
            from_end: true,
            offset,
        },
        _ => PositionAxis {
            from_end: false,
            offset,
        },
    }
}

fn plain(v: LengthPercentage) -> PositionAxis {
    PositionAxis {
        from_end: false,
        offset: v,
    }
}

/// A `<position>`: one to four parts (CSS Values 4 §9, Backgrounds 3 §2.6).
pub(crate) fn position(ts: &[T]) -> Result<BgPosition, Problem> {
    let parts: Vec<Part<'_>> = ts.iter().map(part).collect::<Result<_, _>>()?;
    let bad = |t: &T| t.problem("this is not where a position takes it");
    match parts.as_slice() {
        [] => Err(Problem::new(0, 1, "a position needs a value")),
        [Part::Kw(_, k)] => Ok(if vertical(k) {
            BgPosition {
                x: PositionAxis::CENTER,
                y: axis(k, None),
            }
        } else {
            BgPosition {
                x: axis(k, None),
                y: PositionAxis::CENTER,
            }
        }),
        [Part::Lp(_, v)] => Ok(BgPosition {
            x: plain(*v),
            y: PositionAxis::CENTER,
        }),
        [a, b] => {
            // Two keywords may come in either order; with an offset, the horizontal one first.
            let (a, b) = match (a, b) {
                (Part::Kw(_, ka), Part::Kw(_, kb)) if vertical(ka) || horizontal(kb) => (b, a),
                _ => (a, b),
            };
            let x = match a {
                Part::Kw(t, k) if vertical(k) => return Err(bad(t)),
                Part::Kw(_, k) => axis(k, None),
                Part::Lp(_, v) => plain(*v),
            };
            let y = match b {
                Part::Kw(t, k) if horizontal(k) => return Err(bad(t)),
                Part::Kw(_, k) => axis(k, None),
                Part::Lp(_, v) => plain(*v),
            };
            Ok(BgPosition { x, y })
        }
        parts @ ([_, _, _] | [_, _, _, _]) => {
            // Keywords, each with an optional offset: `right 10px top`, `left 0 bottom 20%`.
            let mut groups: Vec<(&T, &str, Option<LengthPercentage>)> = Vec::new();
            for p in parts {
                match p {
                    Part::Kw(t, k) => groups.push((t, k, None)),
                    Part::Lp(t, v) => match groups.last_mut() {
                        Some((_, k, slot @ None)) if *k != "center" => *slot = Some(*v),
                        _ => return Err(bad(t)),
                    },
                }
            }
            let [(ta, ka, oa), (tb, kb, ob)] = groups.as_slice() else {
                return Err(bad(&ts[0]));
            };
            let (h, v) = match (*ka, *kb) {
                (a, b) if horizontal(a) || vertical(b) => ((ka, oa), (kb, ob)),
                (a, b) if vertical(a) || horizontal(b) => ((kb, ob), (ka, oa)),
                _ => return Err(bad(ta)),
            };
            if vertical(h.0) || horizontal(v.0) {
                return Err(bad(tb));
            }
            Ok(BgPosition {
                x: axis(h.0, *h.1),
                y: axis(v.0, *v.1),
            })
        }
        [_, _, _, _, extra, ..] => Err(match extra {
            Part::Kw(t, _) | Part::Lp(t, _) => t.problem("a position takes up to four values"),
        }),
    }
}

/// `background-position-x` / `-y`: `center`, or an edge and an offset.
pub(crate) fn position_axis(ts: &[T], x: bool) -> Result<PositionAxis, Problem> {
    let parts: Vec<Part<'_>> = ts.iter().map(part).collect::<Result<_, _>>()?;
    let fits = |k: &str| k == "center" || if x { horizontal(k) } else { vertical(k) };
    match parts.as_slice() {
        [Part::Kw(t, k)] if !fits(k) => {
            Err(t.problem(format!("`{k}` is an edge of the other axis")))
        }
        [Part::Kw(_, k)] => Ok(axis(k, None)),
        [Part::Lp(_, v)] => Ok(plain(*v)),
        [Part::Kw(t, k), Part::Lp(_, v)] if fits(k) && *k != "center" => {
            let _ = t;
            Ok(axis(k, Some(*v)))
        }
        _ => Err(whole(
            ts,
            "an axis of a position is `center`, an offset, or an edge and an offset",
        )),
    }
}

/// `background-size`: `cover`, `contain`, or a width and a height, each `auto` or a length.
pub(crate) fn size(ts: &[T]) -> Result<BgSize, Problem> {
    let dim = |t: &T| -> Result<Dimension, Problem> {
        let d = value::dimension(t, false)?.map_err(|_| no_calc(t))?;
        let negative = match d {
            Dimension::Length(l) => l.value < 0.0,
            Dimension::Percent(p) => p < 0.0,
            _ => false,
        };
        if negative {
            return Err(t.problem("a size can't be negative"));
        }
        Ok(d)
    };
    match ts {
        [t] if t.ident() == Some("cover") => Ok(BgSize::Cover),
        [t] if t.ident() == Some("contain") => Ok(BgSize::Contain),
        [w] => Ok(BgSize::Explicit(dim(w)?, Dimension::Auto)),
        [w, h] => Ok(BgSize::Explicit(dim(w)?, dim(h)?)),
        _ => Err(whole(
            ts,
            "a size is `cover`, `contain`, or a width and a height: `100% auto`",
        )),
    }
}

/// `background-repeat`: `repeat-x`, `repeat-y`, or one or two of `repeat`, `space`, `round`,
/// `no-repeat`.
pub(crate) fn repeat(ts: &[T]) -> Result<(BgRepeat, BgRepeat), Problem> {
    let kw = |t: &T| {
        t.ident().and_then(BgRepeat::from_name).ok_or_else(|| {
            let w = t.ident().unwrap_or("");
            t.problem(format!("`{w}` is not a repetition"))
                .maybe_help(did_you_mean(
                    w,
                    [
                        "repeat",
                        "repeat-x",
                        "repeat-y",
                        "no-repeat",
                        "space",
                        "round",
                    ],
                ))
        })
    };
    match ts {
        [t] if t.ident() == Some("repeat-x") => Ok((BgRepeat::Repeat, BgRepeat::NoRepeat)),
        [t] if t.ident() == Some("repeat-y") => Ok((BgRepeat::NoRepeat, BgRepeat::Repeat)),
        [t] => kw(t).map(|r| (r, r)),
        [a, b] => Ok((kw(a)?, kw(b)?)),
        _ => Err(whole(
            ts,
            "a repetition takes one or two keywords: `repeat no-repeat`",
        )),
    }
}

fn boxes(t: &T, text: bool) -> Result<BgBox, Problem> {
    let w = t.ident().unwrap_or("");
    match BgBox::from_name(w) {
        Some(BgBox::Text) if !text => Err(t.problem("`text` is a value of `background-clip`")),
        Some(BgBox::NoClip) => Err(t.problem("`no-clip` is a value of `mask-clip`")),
        Some(b) => Ok(b),
        None => Err(t
            .problem(format!("`{w}` is not a box"))
            .maybe_help(did_you_mean(
                w,
                ["border-box", "padding-box", "content-box", "text"],
            ))),
    }
}

/// The longhands of a list property, one item per layer.
pub(crate) fn longhand(p: css_schema::StyleProp, ts: &[T]) -> Result<Style, Problem> {
    use css_schema::StyleProp as P;
    let name = p.name().unwrap_or("?");
    let parts = layers(ts, name)?;
    Ok(match p {
        P::BackgroundImage => Style::BackgroundImage(
            parts
                .iter()
                .map(|x| image(one(x, name)?))
                .collect::<Result<_, _>>()?,
        ),
        P::BackgroundSize => {
            Style::BackgroundSize(parts.iter().map(|x| size(x)).collect::<Result<_, _>>()?)
        }
        P::BackgroundPositionX | P::BackgroundPositionY => {
            let x = p == P::BackgroundPositionX;
            let v = parts
                .iter()
                .map(|t| position_axis(t, x))
                .collect::<Result<_, _>>()?;
            if x {
                Style::BackgroundPositionX(v)
            } else {
                Style::BackgroundPositionY(v)
            }
        }
        P::BackgroundRepeat => {
            Style::BackgroundRepeat(parts.iter().map(|x| repeat(x)).collect::<Result<_, _>>()?)
        }
        P::BackgroundOrigin | P::BackgroundClip => {
            let clip = p == P::BackgroundClip;
            let v = parts
                .iter()
                .map(|x| boxes(one(x, name)?, clip))
                .collect::<Result<_, _>>()?;
            if clip {
                Style::BackgroundClip(v)
            } else {
                Style::BackgroundOrigin(v)
            }
        }
        P::BackgroundBlendMode => {
            Style::BackgroundBlendMode(
                parts
                    .iter()
                    .map(|x| {
                        let t = one(x, name)?;
                        let w = t.ident().unwrap_or("");
                        BlendMode::from_name(w).ok_or_else(|| {
                            t.problem(format!("`{w}` is not a blend mode")).maybe_help(
                                did_you_mean(w, BlendMode::ALL.iter().filter_map(|k| k.name())),
                            )
                        })
                    })
                    .collect::<Result<_, _>>()?,
            )
        }
        P::BackgroundAttachment => Style::BackgroundAttachment(
            parts
                .iter()
                .map(|x| {
                    let t = one(x, name)?;
                    let w = t.ident().unwrap_or("");
                    BgAttachment::from_name(w).ok_or_else(|| {
                        t.problem(format!("`{w}` is not an attachment"))
                            .maybe_help(did_you_mean(w, ["scroll", "fixed", "local"]))
                    })
                })
                .collect::<Result<_, _>>()?,
        ),
        _ => return Err(whole(ts, format!("`{name}` is not a background longhand"))),
    })
}

/// The `background` shorthand: layers of `<image> || <position> [/ <size>]? || <repeat> ||
/// <attachment> || <box> <box>?`, the last with a color. It sets every longhand it names but
/// `background-blend-mode`, as CSS's does: the ones a layer doesn't give take their initial
/// values.
pub(crate) fn shorthand(ts: &[T]) -> Result<Vec<Style>, Problem> {
    const HELP: &str = "`background: #0a84ff`, `background: url(\"img/a.png\") center / cover no-repeat, linear-gradient(#fff, #eee)`";
    let parts = layers(ts, "background")?;
    let n = parts.len();
    let mut images = Vec::new();
    let (mut xs, mut ys, mut sizes, mut reps, mut atts, mut origins, mut clips) = (
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
    );
    let mut color = Color::Rgba {
        r: 0,
        g: 0,
        b: 0,
        a: 0,
    };
    for (li, layer) in parts.iter().enumerate() {
        let last = li + 1 == n;
        let (mut img, mut pos, mut sz, mut rep, mut att) = (None, None, None, None, None);
        let mut bx: Vec<BgBox> = Vec::new();
        let mut col: Option<Color> = None;
        let mut i = 0;
        while i < layer.len() {
            let t = &layer[i];
            let word = t.ident().unwrap_or("");
            let is_pos = |t: &T| {
                matches!(t.tok, Tok::Pct(_) | Tok::Dim(..))
                    || matches!(t.tok, Tok::Number(v) if v == 0.0)
                    || matches!(
                        t.ident(),
                        Some("left" | "right" | "top" | "bottom" | "center")
                    )
            };
            if is_pos(t) {
                if pos.is_some() {
                    return Err(t.problem("a layer takes one position").help(HELP));
                }
                let end = layer[i..]
                    .iter()
                    .position(|x| !is_pos(x))
                    .map_or(layer.len(), |j| i + j)
                    .min(i + 4);
                pos = Some(position(&layer[i..end]).map_err(|p| p.help(HELP))?);
                i = end;
                if layer.get(i).is_some_and(|x| x.tok == Tok::Slash) {
                    let start = i + 1;
                    let mut end = start;
                    while end < layer.len()
                        && end < start + 2
                        && (matches!(layer[end].tok, Tok::Pct(_) | Tok::Dim(..) | Tok::Number(_))
                            || matches!(layer[end].ident(), Some("auto" | "cover" | "contain")))
                    {
                        end += 1;
                    }
                    if end == start {
                        return Err(layer[i].problem("a size follows `/`").help(HELP));
                    }
                    sz = Some(size(&layer[start..end])?);
                    i = end;
                }
                continue;
            }
            if t.tok == Tok::Slash {
                return Err(t
                    .problem("a size follows a position: `center / cover`")
                    .help(HELP));
            }
            if matches!(word, "repeat-x" | "repeat-y") || BgRepeat::from_name(word).is_some() {
                if rep.is_some() {
                    return Err(t.problem("a layer takes one repetition").help(HELP));
                }
                let two = layer
                    .get(i + 1)
                    .and_then(T::ident)
                    .is_some_and(|w| BgRepeat::from_name(w).is_some())
                    && BgRepeat::from_name(word).is_some();
                let k = if two { 2 } else { 1 };
                rep = Some(repeat(&layer[i..i + k])?);
                i += k;
                continue;
            }
            if let Some(a) = BgAttachment::from_name(word) {
                if att.replace(a).is_some() {
                    return Err(t.problem("a layer takes one attachment").help(HELP));
                }
                i += 1;
                continue;
            }
            if BgBox::from_name(word).is_some() {
                if bx.len() == 2 {
                    return Err(t.problem("a layer takes up to two boxes").help(HELP));
                }
                bx.push(boxes(t, bx.len() == 1 || word == "text")?);
                i += 1;
                continue;
            }
            let as_image = match &t.tok {
                Tok::Ident(w) => w.eq_ignore_ascii_case("none"),
                Tok::Func(f, _) => {
                    f == "url" || f.ends_with("gradient") || f.ends_with("image-set")
                }
                _ => false,
            };
            if as_image {
                if img.is_some() {
                    return Err(t.problem("a layer takes one image").help(HELP));
                }
                img = Some(image(t)?);
                i += 1;
                continue;
            }
            match value::color(t) {
                Ok(c) if last && col.is_none() => col = Some(c),
                Ok(_) if !last => {
                    return Err(t
                        .problem("only the last layer of `background` takes a color")
                        .help(HELP));
                }
                Ok(_) => return Err(t.problem("a layer takes one color").help(HELP)),
                Err(p) => return Err(p.help(HELP)),
            }
            i += 1;
        }
        images.push(img.unwrap_or(Image::None));
        let pos = pos.unwrap_or(BgPosition::START);
        xs.push(pos.x);
        ys.push(pos.y);
        sizes.push(sz.unwrap_or(BgSize::AUTO));
        reps.push(rep.unwrap_or((BgRepeat::Repeat, BgRepeat::Repeat)));
        atts.push(att.unwrap_or(BgAttachment::Scroll));
        // One box is both; two are the origin, then the clip.
        let (origin, clip) = match bx.as_slice() {
            [] => (BgBox::PaddingBox, BgBox::BorderBox),
            [BgBox::Text] => (BgBox::PaddingBox, BgBox::Text),
            [b] => (*b, *b),
            [o, c] => (*o, *c),
            _ => (BgBox::PaddingBox, BgBox::BorderBox),
        };
        if origin == BgBox::Text {
            return Err(whole(layer, "`text` is a clip, the second box").help(HELP));
        }
        origins.push(origin);
        clips.push(clip);
        if let Some(c) = col {
            color = c;
        }
    }
    Ok(vec![
        Style::BackgroundColor(color),
        Style::BackgroundImage(images),
        Style::BackgroundPositionX(xs),
        Style::BackgroundPositionY(ys),
        Style::BackgroundSize(sizes),
        Style::BackgroundRepeat(reps),
        Style::BackgroundAttachment(atts),
        Style::BackgroundOrigin(origins),
        Style::BackgroundClip(clips),
    ])
}

/// The `background-position` shorthand: a position per layer, into its two longhands.
pub(crate) fn position_shorthand(ts: &[T]) -> Result<Vec<Style>, Problem> {
    let parts = layers(ts, "background-position")?;
    let (mut xs, mut ys) = (Vec::new(), Vec::new());
    for p in &parts {
        let pos = position(p)
            .map_err(|e| e.help("`background-position: center`, `right 10px bottom 10px`"))?;
        xs.push(pos.x);
        ys.push(pos.y);
    }
    Ok(vec![
        Style::BackgroundPositionX(xs),
        Style::BackgroundPositionY(ys),
    ])
}

#[cfg(all(test, feature = "compiler"))]
mod tests {
    use super::*;
    use css_schema::StyleProp as P;

    fn ts(text: &str) -> Vec<T> {
        crate::grammar::value::tokens(text).unwrap()
    }

    fn img(text: &str) -> Result<Image, Problem> {
        let t = ts(text);
        image(&t[0])
    }

    fn gradient_of(text: &str) -> Gradient {
        match img(text).unwrap() {
            Image::Gradient(g) => *g,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn every_gradient() {
        let g = gradient_of("linear-gradient(45deg, red, blue 80%)");
        assert_eq!(g.kind, GradientKind::Linear(LinearDir::Angle(45.0)));
        assert_eq!((g.space, g.stops.len()), (ColorSpace::Srgb, 2));
        let g = gradient_of("linear-gradient(to bottom left in oklch longer hue, red, blue)");
        assert_eq!(
            g.kind,
            GradientKind::Linear(LinearDir::Corner { x: -1, y: 1 })
        );
        assert_eq!((g.space, g.hue), (ColorSpace::Oklch, HueMethod::Longer));
        let g = gradient_of("linear-gradient(in display-p3, red, blue)");
        assert_eq!(g.space, ColorSpace::DisplayP3);
        assert_eq!(
            gradient_of("linear-gradient(oklch(70% 0.1 150), red)").space,
            ColorSpace::Oklab,
            "a modern color: Oklab"
        );
        let g = gradient_of(
            "repeating-radial-gradient(circle 20px at left 10px top 30%, red, blue 10px)",
        );
        assert!(g.repeating);
        let GradientKind::Radial { circle, size, at } = g.kind else {
            panic!()
        };
        assert!(circle);
        assert_eq!(size, RadialSize::Circle(Length::px(20.0)));
        assert_eq!(at.x.offset, LengthPercentage::Length(Length::px(10.0)));
        assert_eq!(at.y.offset, LengthPercentage::Percent(30.0));
        let g = gradient_of("radial-gradient(40% 20px, red, blue)");
        assert!(matches!(
            g.kind,
            GradientKind::Radial {
                circle: false,
                size: RadialSize::Ellipse(..),
                ..
            }
        ));
        let g = gradient_of("conic-gradient(from 0.25turn at 50% 30%, red 0deg 90deg, blue 50%)");
        let GradientKind::Conic { from, .. } = g.kind else {
            panic!()
        };
        assert_eq!(from, 90.0);
        assert_eq!(g.stops.len(), 3, "a stop of two positions is two stops");
        let g = gradient_of("linear-gradient(red, 30%, blue)");
        assert!(matches!(g.stops[1], StopItem::Hint(StopPos::Percent(30.0))));
    }

    #[test]
    fn urls_and_image_sets() {
        assert_eq!(
            img("url(\"img/a.png\")").unwrap(),
            Image::Url("img/a.png".into())
        );
        assert_eq!(
            img("image-set(\"a.png\" 1x, url(\"a@2x.png\") 2x, \"a@3x.png\" 288dpi)").unwrap(),
            Image::Set(vec![
                ("a.png".into(), 1.0),
                ("a@2x.png".into(), 2.0),
                ("a@3x.png".into(), 3.0)
            ])
        );
        assert!(
            img("url(\"https://example.com/a.png\")")
                .unwrap_err()
                .message
                .contains("file of the app")
        );
    }

    #[test]
    fn positions() {
        let p = |t: &str| position(&ts(t)).unwrap();
        assert_eq!(p("center"), BgPosition::CENTER);
        assert_eq!(p("top").y, PositionAxis::START);
        assert!(p("right bottom").x.from_end);
        assert_eq!(p("top left"), BgPosition::START);
        let q = p("right 10px bottom 20%");
        assert_eq!(
            (q.x.from_end, q.x.offset, q.y.from_end, q.y.offset),
            (
                true,
                LengthPercentage::Length(Length::px(10.0)),
                true,
                LengthPercentage::Percent(20.0)
            )
        );
        assert_eq!(p("25% 75%").y.offset, LengthPercentage::Percent(75.0));
        assert!(position(&ts("left right")).is_err());
        assert!(position(&ts("10px left")).is_err());
    }

    #[test]
    fn the_shorthand_sets_every_longhand() {
        let all = shorthand(&ts(
            "url(\"a.png\") right 10px top / 50% auto no-repeat fixed content-box, #0a84ff",
        ))
        .unwrap();
        assert_eq!(all.len(), 9);
        assert!(matches!(
            &all[0],
            Style::BackgroundColor(css_schema::Color::Rgba { b: 255, .. })
        ));
        assert!(
            matches!(&all[1], Style::BackgroundImage(v) if v.len() == 2 && v[1] == Image::None)
        );
        assert!(
            matches!(&all[4], Style::BackgroundSize(v) if v[0] == BgSize::Explicit(Dimension::Percent(50.0), Dimension::Auto))
        );
        assert!(
            matches!(&all[5], Style::BackgroundRepeat(v) if v[0] == (BgRepeat::NoRepeat, BgRepeat::NoRepeat))
        );
        assert!(matches!(&all[6], Style::BackgroundAttachment(v) if v[0] == BgAttachment::Fixed));
        assert!(
            matches!(&all[7], Style::BackgroundOrigin(v) if v == &[BgBox::ContentBox, BgBox::PaddingBox])
        );
        assert!(
            matches!(&all[8], Style::BackgroundClip(v) if v == &[BgBox::ContentBox, BgBox::BorderBox])
        );
        // A color alone, as before.
        let c = shorthand(&ts("red")).unwrap();
        assert!(matches!(&c[1], Style::BackgroundImage(v) if v == &[Image::None]));
        let text = shorthand(&ts("linear-gradient(red, blue) text")).unwrap();
        assert!(matches!(&text[8], Style::BackgroundClip(v) if v == &[BgBox::Text]));
    }

    #[test]
    fn longhands_take_lists() {
        let l = |p: P, t: &str| longhand(p, &ts(t));
        assert!(
            matches!(l(P::BackgroundRepeat, "repeat-x, space round").unwrap(),
            Style::BackgroundRepeat(v) if v == vec![(BgRepeat::Repeat, BgRepeat::NoRepeat), (BgRepeat::Space, BgRepeat::Round)])
        );
        assert!(
            matches!(l(P::BackgroundBlendMode, "multiply, screen").unwrap(),
            Style::BackgroundBlendMode(v) if v == vec![BlendMode::Multiply, BlendMode::Screen])
        );
        assert!(
            matches!(l(P::BackgroundPositionX, "right 4px, center").unwrap(),
            Style::BackgroundPositionX(v) if v[0].from_end && v[1] == PositionAxis::CENTER)
        );
        assert!(matches!(l(P::BackgroundSize, "cover, 10px").unwrap(),
            Style::BackgroundSize(v) if v[0] == BgSize::Cover));
    }

    #[test]
    fn the_spec_s_examples() {
        for v in [
            "url(\"img/hero.jpg\") center / cover no-repeat, #1c1c1e",
            "linear-gradient(to right in oklch, var(--accent), color-mix(in oklch, var(--accent), white 30%))",
            "conic-gradient(from -90deg, var(--accent) 72%, var(--separator) 0)",
            "repeating-linear-gradient(45deg, #0000 0 6px, rgb(0 0 0 / 0.06) 6px 12px)",
            "linear-gradient(#ff9f0a, #ff375f) text",
        ] {
            shorthand(&ts(v)).unwrap_or_else(|e| panic!("{v}: {e:?}"));
        }
        longhand(
            P::BackgroundImage,
            &ts("image-set(\"img/logo.png\" 1x, \"img/logo@2x.png\" 2x, \"img/logo@3x.png\" 3x)"),
        )
        .unwrap();
    }

    #[test]
    fn mistakes_say_why() {
        let e = |t: &str| shorthand(&ts(t)).unwrap_err().message;
        assert!(e("red, blue").contains("only the last layer"));
        assert!(e("url(\"a.png\") url(\"b.png\")").contains("one image"));
        assert!(e("linear-gradient(red)").contains("at least two"));
        assert!(e("linear-gradient(red, 10%, 20%, blue)").contains("hint"));
        assert!(e("radial-gradient(circle 10%, red, blue)").contains("not a percentage"));
        assert!(e("linear-gradient(to middle, red, blue)").contains("side"));
        assert!(e("linear-gradient(red calc(10px + 5%), blue)").contains("calc()"));
        assert!(
            img("cross-fade(red, blue)")
                .unwrap_err()
                .message
                .contains("supported yet")
        );
        assert!(
            img("linear-gradiant(red, blue)")
                .unwrap_err()
                .help
                .unwrap()
                .contains("linear-gradient")
        );
        let b = longhand(P::BackgroundOrigin, &ts("text"))
            .unwrap_err()
            .message;
        assert!(b.contains("background-clip"), "{b}");
        let r = longhand(P::BackgroundRepeat, &ts("repeat-z")).unwrap_err();
        assert!(r.help.unwrap().contains("repeat-x"));
    }

    #[test]
    fn foldable_calc_in_gradient_stops() {
        let lin = img("linear-gradient(90deg, red calc(0.2 * 100%), blue 0)").unwrap();
        let Image::Gradient(g) = lin else {
            panic!("expected gradient");
        };
        assert_eq!(
            g.stops[0],
            StopItem::Color {
                color: css_schema::Color::rgb(255, 0, 0),
                at: Some(StopPos::Percent(20.0)),
            }
        );
        let conic = img("conic-gradient(from 0deg, #00ff00 calc(0.2 * 360deg), #ff0000 0)").unwrap();
        let Image::Gradient(c) = conic else {
            panic!("expected conic gradient");
        };
        assert_eq!(
            c.stops[0],
            StopItem::Color {
                color: css_schema::Color::rgb(0, 255, 0),
                at: Some(StopPos::Angle(72.0)),
            }
        );
    }
}
