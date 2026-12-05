//! `clip-path` (CSS Masking 1, CSS Shapes 1): a basic shape — `inset()`,
//! `rect()`, `xywh()`, `circle()`, `ellipse()`, `polygon()`, `path()` — and a reference box.
//! `path()` takes SVG path data, made absolute and drawn in lines and cubics here.

use css_schema::{
    BgPosition, Calc, ClipPath, GeometryBox, Length, LengthPercentage, PathCommand, Shape,
    ShapeRadius,
};

use crate::grammar::Problem;
use crate::grammar::background::position;
use crate::grammar::value::{self, T, Tok};
use crate::suggest::did_you_mean;

const HELP: &str = "`clip-path: circle(40% at 30% 50%)`, `inset(8px round 12px)`, `polygon(50% 0, 100% 100%, 0 100%)`, `padding-box`";

fn whole(ts: &[T], msg: impl Into<String>) -> Problem {
    let (at, end) = match (ts.first(), ts.last()) {
        (Some(a), Some(b)) => (a.at, b.at + b.len),
        _ => (0, 1),
    };
    Problem::new(at, end.saturating_sub(at).max(1), msg)
}

/// `clip-path`: `none`, or a shape and a box in either order, or a box alone.
pub(crate) fn clip_path(ts: &[T]) -> Result<Option<ClipPath>, Problem> {
    if let [t] = ts
        && t.ident() == Some("none")
    {
        return Ok(None);
    }
    let (mut shape, mut reference) = (None, None);
    for t in ts {
        match &t.tok {
            Tok::Func(f, _) if f == "url" => {
                return Err(t
                    .problem("`clip-path: url()` names an SVG element, which a native view has not")
                    .help(HELP));
            }
            Tok::Func(f, args) => {
                if shape.is_some() {
                    return Err(t.problem("`clip-path` takes one shape").help(HELP));
                }
                shape = Some(basic_shape(t, f, args)?);
            }
            Tok::Ident(w) => {
                let b = match w.as_str() {
                    "fill-box" | "stroke-box" | "view-box" => GeometryBox::BorderBox,
                    _ => GeometryBox::from_name(w).ok_or_else(|| {
                        t.problem(format!("`{w}` is not a box of `clip-path`"))
                            .maybe_help(did_you_mean(
                                w,
                                ["border-box", "padding-box", "content-box", "margin-box"],
                            ))
                    })?,
                };
                if reference.replace(b).is_some() {
                    return Err(t.problem("`clip-path` takes one box").help(HELP));
                }
            }
            _ => return Err(t.problem("expected a shape or a box").help(HELP)),
        }
    }
    if shape.is_none() && reference.is_none() {
        return Err(whole(ts, "`clip-path` needs a shape or a box").help(HELP));
    }
    Ok(Some(ClipPath {
        shape,
        reference: reference.unwrap_or(GeometryBox::BorderBox),
    }))
}

fn lp(t: &T) -> Result<LengthPercentage, Problem> {
    value::length_percentage(t)?.map_err(|_| {
        t.problem("`calc()` here isn't supported yet")
            .help("`calc()` is taken by the offsets of `inset()`, `rect()` and `xywh()`")
    })
}

fn non_negative(t: &T) -> Result<LengthPercentage, Problem> {
    let v = lp(t)?;
    let negative = match v {
        LengthPercentage::Length(l) => l.value < 0.0,
        LengthPercentage::Percent(p) => p < 0.0,
    };
    if negative {
        return Err(t.problem("this can't be negative"));
    }
    Ok(v)
}

/// An offset of `inset()`: a length, a percentage or an expression of them.
fn offset(t: &T) -> Result<Calc, Problem> {
    Ok(match value::length_percentage(t)? {
        Ok(LengthPercentage::Length(l)) => Calc::Length(l),
        Ok(LengthPercentage::Percent(p)) => Calc::Percent(p),
        Err(c) => c,
    })
}

/// `100% - a - b`: the offset of a far edge from the box's.
fn from_far(a: Calc, b: Option<Calc>) -> Calc {
    let mut sum = vec![Calc::Percent(100.0), Calc::Scale(Box::new(a), -1.0)];
    if let Some(b) = b {
        sum.push(Calc::Scale(Box::new(b), -1.0));
    }
    Calc::Sum(sum)
}

/// The corners after `round`: `border-radius`'s syntax.
fn round(ts: &[T]) -> Result<Corners, Problem> {
    let mut parts = ts.split(|t| t.tok == Tok::Slash);
    let (h, v) = (parts.next().unwrap_or(ts), parts.next());
    if parts.next().is_some() || h.is_empty() || v.is_some_and(<[T]>::is_empty) {
        return Err(whole(
            ts,
            "`round` takes one to four radii, then `/` and vertical ones",
        ));
    }
    let four = |ts: &[T]| -> Result<[LengthPercentage; 4], Problem> {
        let v: Vec<LengthPercentage> = ts.iter().map(non_negative).collect::<Result<_, _>>()?;
        Ok(match v.as_slice() {
            [a] => [*a; 4],
            [a, b] => [*a, *b, *a, *b],
            [a, b, c] => [*a, *b, *c, *b],
            [a, b, c, d] => [*a, *b, *c, *d],
            _ => return Err(whole(ts, "`round` takes one to four radii")),
        })
    };
    let h = four(h)?;
    let v = match v {
        Some(v) => four(v)?,
        None => h,
    };
    Ok(std::array::from_fn(|i| (h[i], v[i])))
}

const ZERO: LengthPercentage = LengthPercentage::Length(Length {
    value: 0.0,
    unit: css_schema::LengthUnit::Px,
});

/// The radii of four corners (horizontal, vertical; top-left first).
type Corners = [(LengthPercentage, LengthPercentage); 4];

/// Arguments and the `round` that may end them.
fn split_round(ts: &[T]) -> Result<(&[T], Corners), Problem> {
    match ts.iter().position(|t| t.ident() == Some("round")) {
        Some(i) => Ok((&ts[..i], round(&ts[i + 1..])?)),
        None => Ok((ts, [(ZERO, ZERO); 4])),
    }
}

fn basic_shape(t: &T, f: &str, args: &[Vec<T>]) -> Result<Shape, Problem> {
    let one = |what: &str| -> Result<&[T], Problem> {
        match args {
            [a] => Ok(a.as_slice()),
            [] => Ok(&[]),
            _ => Err(t.problem(format!("`{what}()` takes no commas"))),
        }
    };
    Ok(match f {
        "inset" => {
            let (ts, round) = split_round(one("inset")?)?;
            let v: Vec<Calc> = ts.iter().map(offset).collect::<Result<_, _>>()?;
            let edges = match v.as_slice() {
                [a] => [a.clone(), a.clone(), a.clone(), a.clone()],
                [a, b] => [a.clone(), b.clone(), a.clone(), b.clone()],
                [a, b, c] => [a.clone(), b.clone(), c.clone(), b.clone()],
                [a, b, c, d] => [a.clone(), b.clone(), c.clone(), d.clone()],
                _ => return Err(t.problem("`inset()` takes one to four offsets").help(HELP)),
            };
            Shape::Inset { edges, round }
        }
        "rect" => {
            let (ts, round) = split_round(one("rect")?)?;
            let side = |t: &T| -> Result<Option<Calc>, Problem> {
                if t.ident() == Some("auto") {
                    Ok(None)
                } else {
                    offset(t).map(Some)
                }
            };
            let [top, right, bottom, left] = ts else {
                return Err(t
                    .problem("`rect()` takes four edges: top, right, bottom, left")
                    .help("`rect(0 100% 50% 0)`"));
            };
            let zero = || Calc::Length(Length::px(0.0));
            Shape::Inset {
                edges: [
                    side(top)?.unwrap_or_else(zero),
                    side(right)?.map_or_else(zero, |r| from_far(r, None)),
                    side(bottom)?.map_or_else(zero, |b| from_far(b, None)),
                    side(left)?.unwrap_or_else(zero),
                ],
                round,
            }
        }
        "xywh" => {
            let (ts, round) = split_round(one("xywh")?)?;
            let [x, y, w, h] = ts else {
                return Err(t.problem("`xywh()` takes a position and a size: `xywh(0 0 100% 50%)`"));
            };
            for s in [w, h] {
                if let Ok(Ok(v)) = value::length_percentage(s) {
                    let negative = match v {
                        LengthPercentage::Length(l) => l.value < 0.0,
                        LengthPercentage::Percent(p) => p < 0.0,
                    };
                    if negative {
                        return Err(s.problem("a size can't be negative"));
                    }
                }
            }
            let (x, y) = (offset(x)?, offset(y)?);
            Shape::Inset {
                edges: [
                    y.clone(),
                    from_far(x.clone(), Some(offset(w)?)),
                    from_far(y, Some(offset(h)?)),
                    x,
                ],
                round,
            }
        }
        "circle" | "ellipse" => {
            let ts = one(f)?;
            let (radii, at) = match ts.iter().position(|x| x.ident() == Some("at")) {
                Some(i) => (&ts[..i], position(&ts[i + 1..]).map_err(|p| p.help(HELP))?),
                None => (ts, BgPosition::CENTER),
            };
            let radius = |t: &T| -> Result<ShapeRadius, Problem> {
                Ok(match t.ident() {
                    Some("closest-side") => ShapeRadius::ClosestSide,
                    Some("farthest-side") => ShapeRadius::FarthestSide,
                    _ => ShapeRadius::Length(non_negative(t)?),
                })
            };
            if f == "circle" {
                let r = match radii {
                    [] => ShapeRadius::ClosestSide,
                    [r] => radius(r)?,
                    [_, extra, ..] => return Err(extra.problem("`circle()` takes one radius")),
                };
                Shape::Circle { r, at }
            } else {
                let (rx, ry) = match radii {
                    [] => (ShapeRadius::ClosestSide, ShapeRadius::ClosestSide),
                    [a, b] => (radius(a)?, radius(b)?),
                    _ => {
                        return Err(t.problem("`ellipse()` takes two radii, or none").help(HELP));
                    }
                };
                Shape::Ellipse { rx, ry, at }
            }
        }
        "polygon" => {
            let (even_odd, rest) = fill_rule(args);
            let points = rest
                .iter()
                .map(|p| match p.as_slice() {
                    [x, y] => Ok((lp(x)?, lp(y)?)),
                    _ => Err(whole(p, "a point of `polygon()` is `x y`").help(HELP)),
                })
                .collect::<Result<Vec<_>, _>>()?;
            if points.len() < 3 {
                return Err(t.problem("`polygon()` takes at least three points"));
            }
            if points.len() > ClipPath::MAX_COMMANDS {
                return Err(t.problem(format!(
                    "`polygon()` takes at most {} points",
                    ClipPath::MAX_COMMANDS
                )));
            }
            Shape::Polygon { even_odd, points }
        }
        "path" => {
            let (even_odd, rest) = fill_rule(args);
            let [d] = rest else {
                return Err(t.problem("`path()` takes a fill rule and SVG path data"));
            };
            let [
                T {
                    tok: Tok::Str(data),
                    ..
                },
            ] = d.as_slice()
            else {
                return Err(whole(
                    d,
                    "`path()` takes its data as a string: `path(\"M0 0 L10 0 Z\")`",
                ));
            };
            let commands = svg_path(data).map_err(|m| whole(d, m))?;
            if commands.len() > ClipPath::MAX_COMMANDS {
                return Err(t.problem(format!(
                    "`path()` takes at most {} commands",
                    ClipPath::MAX_COMMANDS
                )));
            }
            Shape::Path { even_odd, commands }
        }
        "shape" => {
            return Err(t
                .problem("`shape()` isn't supported yet")
                .help("write the same with `path()`"));
        }
        _ => {
            return Err(t
                .problem(format!("`{f}()` is not a shape"))
                .maybe_help(did_you_mean(
                    f,
                    [
                        "inset", "rect", "xywh", "circle", "ellipse", "polygon", "path",
                    ],
                )));
        }
    })
}

/// A leading `nonzero` or `evenodd` argument.
fn fill_rule(args: &[Vec<T>]) -> (bool, &[Vec<T>]) {
    match args.first().map(Vec::as_slice) {
        Some([t]) if t.ident() == Some("evenodd") => (true, &args[1..]),
        Some([t]) if t.ident() == Some("nonzero") => (false, &args[1..]),
        _ => (false, args),
    }
}

/// SVG path data (SVG 2 §9.3): every command made absolute; `H`, `V` lines, `Q`, `T`, `S`
/// and `A` cubics.
pub(crate) fn svg_path(data: &str) -> Result<Vec<PathCommand>, String> {
    let b = data.as_bytes();
    let mut i = 0;
    let skip = |i: &mut usize| {
        while *i < b.len() && (b[*i].is_ascii_whitespace() || b[*i] == b',') {
            *i += 1;
        }
    };
    let number = |i: &mut usize| -> Result<f32, String> {
        skip(i);
        let start = *i;
        if *i < b.len() && (b[*i] == b'+' || b[*i] == b'-') {
            *i += 1;
        }
        let mut dot = false;
        while *i < b.len() && (b[*i].is_ascii_digit() || (b[*i] == b'.' && !dot)) {
            dot |= b[*i] == b'.';
            *i += 1;
        }
        if *i < b.len() && (b[*i] == b'e' || b[*i] == b'E') {
            *i += 1;
            if *i < b.len() && (b[*i] == b'+' || b[*i] == b'-') {
                *i += 1;
            }
            while *i < b.len() && b[*i].is_ascii_digit() {
                *i += 1;
            }
        }
        data[start..*i]
            .parse::<f32>()
            .ok()
            .filter(|v| v.is_finite())
            .ok_or_else(|| format!("`path()`: a number was expected at {start}"))
    };
    let flag = |i: &mut usize| -> Result<bool, String> {
        skip(i);
        match b.get(*i) {
            Some(b'0') => {
                *i += 1;
                Ok(false)
            }
            Some(b'1') => {
                *i += 1;
                Ok(true)
            }
            _ => Err("`path()`: an arc's flags are 0 or 1".into()),
        }
    };
    let mut out = Vec::new();
    let (mut cx, mut cy, mut sx, mut sy) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
    // The last control point, for `S` and `T`.
    let mut last_cubic: Option<(f32, f32)> = None;
    let mut last_quad: Option<(f32, f32)> = None;
    let mut cmd = 0u8;
    loop {
        skip(&mut i);
        if i >= b.len() {
            break;
        }
        if b[i].is_ascii_alphabetic() {
            cmd = b[i];
            i += 1;
        } else if cmd == 0 {
            return Err("`path()` starts with a command: `M`".into());
        } else if cmd == b'M' {
            cmd = b'L';
        } else if cmd == b'm' {
            cmd = b'l';
        }
        let rel = cmd.is_ascii_lowercase();
        let (ox, oy) = if rel { (cx, cy) } else { (0.0, 0.0) };
        let (mut cubic, mut quad) = (None, None);
        match cmd.to_ascii_uppercase() {
            b'M' => {
                let (x, y) = (number(&mut i)? + ox, number(&mut i)? + oy);
                out.push(PathCommand::Move(x, y));
                (cx, cy, sx, sy) = (x, y, x, y);
            }
            b'L' => {
                let (x, y) = (number(&mut i)? + ox, number(&mut i)? + oy);
                out.push(PathCommand::Line(x, y));
                (cx, cy) = (x, y);
            }
            b'H' => {
                cx = number(&mut i)? + ox;
                out.push(PathCommand::Line(cx, cy));
            }
            b'V' => {
                cy = number(&mut i)? + oy;
                out.push(PathCommand::Line(cx, cy));
            }
            b'C' | b'S' => {
                let (x1, y1) = if cmd.eq_ignore_ascii_case(&b'C') {
                    (number(&mut i)? + ox, number(&mut i)? + oy)
                } else {
                    // The reflection of the last cubic's second control point.
                    last_cubic.map_or((cx, cy), |(px, py)| (2.0 * cx - px, 2.0 * cy - py))
                };
                let (x2, y2) = (number(&mut i)? + ox, number(&mut i)? + oy);
                let (x, y) = (number(&mut i)? + ox, number(&mut i)? + oy);
                out.push(PathCommand::Cubic([x1, y1, x2, y2, x, y]));
                cubic = Some((x2, y2));
                (cx, cy) = (x, y);
            }
            b'Q' | b'T' => {
                let (qx, qy) = if cmd.eq_ignore_ascii_case(&b'Q') {
                    (number(&mut i)? + ox, number(&mut i)? + oy)
                } else {
                    last_quad.map_or((cx, cy), |(px, py)| (2.0 * cx - px, 2.0 * cy - py))
                };
                let (x, y) = (number(&mut i)? + ox, number(&mut i)? + oy);
                out.push(PathCommand::Cubic([
                    cx + 2.0 / 3.0 * (qx - cx),
                    cy + 2.0 / 3.0 * (qy - cy),
                    x + 2.0 / 3.0 * (qx - x),
                    y + 2.0 / 3.0 * (qy - y),
                    x,
                    y,
                ]));
                quad = Some((qx, qy));
                (cx, cy) = (x, y);
            }
            b'A' => {
                let (rx, ry, rot) = (number(&mut i)?, number(&mut i)?, number(&mut i)?);
                let (large, sweep) = (flag(&mut i)?, flag(&mut i)?);
                let (x, y) = (number(&mut i)? + ox, number(&mut i)? + oy);
                arc(&mut out, (cx, cy), (rx, ry, rot), large, sweep, (x, y));
                (cx, cy) = (x, y);
            }
            b'Z' => {
                out.push(PathCommand::Close);
                (cx, cy) = (sx, sy);
            }
            other => {
                return Err(format!(
                    "`path()`: `{}` is not a command of SVG path data",
                    other as char
                ));
            }
        }
        last_cubic = cubic;
        last_quad = quad;
        if out
            .first()
            .is_some_and(|c| !matches!(c, PathCommand::Move(..)))
        {
            return Err("`path()` starts with a command: `M`".into());
        }
    }
    if out.is_empty() {
        return Err("`path()` is empty".into());
    }
    Ok(out)
}

/// An elliptical arc as cubics (SVG 2 Appendix B.2.4, the center parametrization), at most a
/// quarter turn each.
fn arc(
    out: &mut Vec<PathCommand>,
    (x1, y1): (f32, f32),
    (rx, ry, rot): (f32, f32, f32),
    large: bool,
    sweep: bool,
    (x2, y2): (f32, f32),
) {
    let (mut rx, mut ry) = (f64::from(rx).abs(), f64::from(ry).abs());
    if rx == 0.0 || ry == 0.0 || (x1 == x2 && y1 == y2) {
        if x1 != x2 || y1 != y2 {
            out.push(PathCommand::Line(x2, y2));
        }
        return;
    }
    let (x1, y1, x2, y2) = (f64::from(x1), f64::from(y1), f64::from(x2), f64::from(y2));
    let phi = f64::from(rot).to_radians();
    let (sin, cos) = phi.sin_cos();
    let (dx, dy) = ((x1 - x2) / 2.0, (y1 - y2) / 2.0);
    let (x1p, y1p) = (cos * dx + sin * dy, -sin * dx + cos * dy);
    let lambda = (x1p * x1p) / (rx * rx) + (y1p * y1p) / (ry * ry);
    if lambda > 1.0 {
        rx *= lambda.sqrt();
        ry *= lambda.sqrt();
    }
    let num = (rx * rx * ry * ry - rx * rx * y1p * y1p - ry * ry * x1p * x1p).max(0.0);
    let den = rx * rx * y1p * y1p + ry * ry * x1p * x1p;
    let mut k = if den > 0.0 { (num / den).sqrt() } else { 0.0 };
    if large == sweep {
        k = -k;
    }
    let (cxp, cyp) = (k * rx * y1p / ry, -k * ry * x1p / rx);
    let (cx, cy) = (
        cos * cxp - sin * cyp + (x1 + x2) / 2.0,
        sin * cxp + cos * cyp + (y1 + y2) / 2.0,
    );
    let angle = |ux: f64, uy: f64, vx: f64, vy: f64| {
        let a = (ux * vy - uy * vx).atan2(ux * vx + uy * vy);
        if a.is_nan() { 0.0 } else { a }
    };
    let t1 = angle(1.0, 0.0, (x1p - cxp) / rx, (y1p - cyp) / ry);
    let mut dt = angle(
        (x1p - cxp) / rx,
        (y1p - cyp) / ry,
        (-x1p - cxp) / rx,
        (-y1p - cyp) / ry,
    );
    let tau = std::f64::consts::TAU;
    if !sweep && dt > 0.0 {
        dt -= tau;
    } else if sweep && dt < 0.0 {
        dt += tau;
    }
    let n = (dt.abs() / (tau / 4.0)).ceil().max(1.0);
    let step = dt / n;
    let kappa = 4.0 / 3.0 * (step / 4.0).tan();
    let point = |t: f64| {
        let (s, c) = t.sin_cos();
        (
            cx + rx * c * cos - ry * s * sin,
            cy + rx * c * sin + ry * s * cos,
        )
    };
    let deriv = |t: f64| {
        let (s, c) = t.sin_cos();
        (-rx * s * cos - ry * c * sin, -rx * s * sin + ry * c * cos)
    };
    let mut t = t1;
    for _ in 0..n as usize {
        let (p0, p3) = (point(t), point(t + step));
        let (d0, d3) = (deriv(t), deriv(t + step));
        out.push(PathCommand::Cubic([
            (p0.0 + kappa * d0.0) as f32,
            (p0.1 + kappa * d0.1) as f32,
            (p3.0 - kappa * d3.0) as f32,
            (p3.1 - kappa * d3.1) as f32,
            p3.0 as f32,
            p3.1 as f32,
        ]));
        t += step;
    }
    // The end is exactly the command's.
    if let Some(PathCommand::Cubic(c)) = out.last_mut() {
        c[4] = x2 as f32;
        c[5] = y2 as f32;
    }
}

#[cfg(all(test, feature = "compiler"))]
mod tests {
    use super::*;

    fn ts(text: &str) -> Vec<T> {
        crate::grammar::value::tokens(text).unwrap()
    }

    fn clip(text: &str) -> Result<Option<ClipPath>, Problem> {
        clip_path(&ts(text))
    }

    #[test]
    fn every_shape() {
        let c = clip("circle(40% at 30% 50%)").unwrap().unwrap();
        assert!(matches!(
            c.shape,
            Some(Shape::Circle {
                r: ShapeRadius::Length(LengthPercentage::Percent(40.0)),
                ..
            })
        ));
        assert_eq!(c.reference, GeometryBox::BorderBox);
        let c = clip("inset(8px 4px round 12px / 6px) padding-box")
            .unwrap()
            .unwrap();
        assert_eq!(c.reference, GeometryBox::PaddingBox);
        let Some(Shape::Inset { edges, round }) = c.shape else {
            panic!()
        };
        assert_eq!(edges[1], Calc::Length(Length::px(4.0)));
        assert_eq!(round[2].1, LengthPercentage::Length(Length::px(6.0)));
        assert!(matches!(
            clip("rect(0 auto 50% 0)").unwrap().unwrap().shape,
            Some(Shape::Inset { .. })
        ));
        assert!(matches!(
            clip("xywh(10px 10px 50% 40px round 8px)")
                .unwrap()
                .unwrap()
                .shape,
            Some(Shape::Inset { .. })
        ));
        assert!(matches!(
            clip("ellipse(closest-side farthest-side at left)")
                .unwrap()
                .unwrap()
                .shape,
            Some(Shape::Ellipse {
                rx: ShapeRadius::ClosestSide,
                ..
            })
        ));
        let p = clip("polygon(evenodd, 50% 0, 100% 100%, 0 100%)")
            .unwrap()
            .unwrap();
        assert!(
            matches!(p.shape, Some(Shape::Polygon { even_odd: true, ref points }) if points.len() == 3)
        );
        assert_eq!(clip("none").unwrap(), None);
        assert_eq!(
            clip("content-box").unwrap().unwrap(),
            ClipPath {
                shape: None,
                reference: GeometryBox::ContentBox
            }
        );
    }

    #[test]
    fn svg_path_data_is_made_absolute() {
        let c = svg_path("M10 10 h20 v20 H10 z m5 5 l1,1 q10 0 10 10 t10 10 c1 1 2 2 3 3 s4 4 5 5")
            .unwrap();
        assert_eq!(c[0], PathCommand::Move(10.0, 10.0));
        assert_eq!(c[1], PathCommand::Line(30.0, 10.0));
        assert_eq!(c[2], PathCommand::Line(30.0, 30.0));
        assert_eq!(c[4], PathCommand::Close);
        assert_eq!(
            c[5],
            PathCommand::Move(15.0, 15.0),
            "after `z` the start is current"
        );
        assert_eq!(c[6], PathCommand::Line(16.0, 16.0));
        assert!(matches!(c[7], PathCommand::Cubic([.., x, y]) if x == 26.0 && y == 26.0));
        assert!(matches!(c[8], PathCommand::Cubic([.., x, y]) if x == 36.0 && y == 36.0));
        assert!(matches!(c[10], PathCommand::Cubic([.., x, y]) if x == 44.0 && y == 44.0));
        // A half circle: two quarter cubics ending at the arc's end.
        let a = svg_path("M0 0 A10 10 0 0 1 20 0").unwrap();
        assert_eq!(a.len(), 3);
        let PathCommand::Cubic(q) = a[1] else {
            panic!()
        };
        assert!(
            (q[4] - 10.0).abs() < 1e-4 && (q[5] + 10.0).abs() < 1e-4,
            "{q:?}"
        );
        assert!(matches!(a[2], PathCommand::Cubic([.., x, y]) if x == 20.0 && y == 0.0));
        assert!(svg_path("L0 0").is_err());
        assert!(svg_path("M0 0 X1").is_err());
    }

    #[test]
    fn mistakes_say_why() {
        let e = |t: &str| clip(t).unwrap_err().message;
        assert!(e("url(#mask)").contains("SVG"));
        assert!(e("circle(-1px)").contains("negative"));
        assert!(e("polygon(0 0, 1px 1px)").contains("three"));
        assert!(e("circle(1px) inset(1px)").contains("one shape"));
        assert!(e("ellipse(1px)").contains("two radii"));
        assert!(
            clip("cirle(1px)")
                .unwrap_err()
                .help
                .unwrap()
                .contains("circle")
        );
        assert!(
            clip("pading-box")
                .unwrap_err()
                .help
                .unwrap()
                .contains("padding-box")
        );
    }
}
