//! Transforms (CSS Transforms 1 and 2): every function of `transform`, the
//! individual `translate`, `rotate` and `scale`, `transform-origin`, `transform-box`,
//! `perspective`, `perspective-origin`, `backface-visibility`, `transform-style`.

use css_schema::{
    BackfaceVisibility, BgPosition, Calc, Length, LengthPercentage, Style, StyleProp, TransformBox,
    TransformFn, TransformStyle,
};

use crate::grammar::Problem;
use crate::grammar::background::position;
use crate::grammar::value::{self, T, Tok};
use crate::suggest::did_you_mean;

/// The most functions of one `transform`: the wire's bound of a list.
const MAX_FNS: usize = 255;

const FUNCTIONS: [&str; 21] = [
    "matrix",
    "matrix3d",
    "translate",
    "translatex",
    "translatey",
    "translatez",
    "translate3d",
    "scale",
    "scalex",
    "scaley",
    "scalez",
    "scale3d",
    "rotate",
    "rotatex",
    "rotatey",
    "rotatez",
    "rotate3d",
    "skew",
    "skewx",
    "skewy",
    "perspective",
];

fn whole(ts: &[T], msg: impl Into<String>) -> Problem {
    let (at, end) = match (ts.first(), ts.last()) {
        (Some(a), Some(b)) => (a.at, b.at + b.len),
        _ => (0, 1),
    };
    Problem::new(at, end.saturating_sub(at).max(1), msg)
}

/// A `<length-percentage>` or an expression of one, as an expression.
fn lp(t: &T) -> Result<Calc, Problem> {
    Ok(match value::length_percentage(t)? {
        Ok(LengthPercentage::Length(l)) => Calc::Length(l),
        Ok(LengthPercentage::Percent(p)) => Calc::Percent(p),
        Err(c) => c,
    })
}

/// A `<length>` (a z, a perspective) or an expression of lengths.
fn length(t: &T) -> Result<Calc, Problem> {
    let c = match &t.tok {
        Tok::Pct(_) => return Err(t.problem("a depth is a length, not a percentage")),
        Tok::Func(f, _) if value::is_calc(f) => value::calc(t)?,
        _ => Calc::Length(value::length(t)?),
    };
    if c.has_percent() {
        return Err(t.problem("a depth is a length, not a percentage"));
    }
    Ok(c)
}

/// A `<number>` or a `<percentage>` of `scale` (CSS Transforms 2: `50%` is 0.5).
fn factor(t: &T) -> Result<f32, Problem> {
    match value::folded(t).tok {
        Tok::Pct(p) => Ok(p / 100.0),
        _ => value::number(t),
    }
}

const ZERO: Calc = Calc::Length(Length {
    value: 0.0,
    unit: css_schema::LengthUnit::Px,
});

/// `transform`: `none`, or functions.
pub(crate) fn transform(ts: &[T]) -> Result<Vec<TransformFn>, Problem> {
    if let [t] = ts
        && t.ident() == Some("none")
    {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    for t in ts {
        let Tok::Func(f, args) = &t.tok else {
            return Err(t.problem("expected a transform function"));
        };
        out.push(function(t, f, args)?);
    }
    if out.len() > MAX_FNS {
        return Err(ts[MAX_FNS].problem(format!("a transform has at most {MAX_FNS} functions")));
    }
    Ok(out)
}

fn function(t: &T, f: &str, args: &[Vec<T>]) -> Result<TransformFn, Problem> {
    let arg = |i: usize| -> Result<&T, Problem> {
        match args.get(i).map(Vec::as_slice) {
            Some([x]) => Ok(x),
            Some([_, extra, ..]) => {
                Err(extra.problem(format!("the arguments of `{f}()` are separated by commas")))
            }
            _ => Err(t.problem(format!("`{f}()` misses an argument"))),
        }
    };
    let n = args.len();
    let count = |want: &[usize]| -> Result<(), Problem> {
        if want.contains(&n) {
            Ok(())
        } else {
            Err(t.problem(format!("`{f}()` has the wrong number of arguments")))
        }
    };
    let angle = |i: usize| arg(i).and_then(value::angle_deg);
    Ok(match f {
        "matrix" => {
            count(&[6])?;
            let mut m = [0.0; 6];
            for (i, v) in m.iter_mut().enumerate() {
                *v = value::number(arg(i)?)?;
            }
            TransformFn::Matrix(m)
        }
        "matrix3d" => {
            count(&[16])?;
            let mut m = [0.0; 16];
            for (i, v) in m.iter_mut().enumerate() {
                *v = value::number(arg(i)?)?;
            }
            TransformFn::Matrix3d(m)
        }
        "translate" => {
            count(&[1, 2])?;
            let y = if n == 2 { lp(arg(1)?)? } else { ZERO };
            TransformFn::Translate(lp(arg(0)?)?, y, ZERO)
        }
        "translatex" => {
            count(&[1])?;
            TransformFn::Translate(lp(arg(0)?)?, ZERO, ZERO)
        }
        "translatey" => {
            count(&[1])?;
            TransformFn::Translate(ZERO, lp(arg(0)?)?, ZERO)
        }
        "translatez" => {
            count(&[1])?;
            TransformFn::Translate(ZERO, ZERO, length(arg(0)?)?)
        }
        "translate3d" => {
            count(&[3])?;
            TransformFn::Translate(lp(arg(0)?)?, lp(arg(1)?)?, length(arg(2)?)?)
        }
        "scale" => {
            count(&[1, 2])?;
            let x = factor(arg(0)?)?;
            let y = if n == 2 { factor(arg(1)?)? } else { x };
            TransformFn::Scale(x, y, 1.0)
        }
        "scalex" => {
            count(&[1])?;
            TransformFn::Scale(factor(arg(0)?)?, 1.0, 1.0)
        }
        "scaley" => {
            count(&[1])?;
            TransformFn::Scale(1.0, factor(arg(0)?)?, 1.0)
        }
        "scalez" => {
            count(&[1])?;
            TransformFn::Scale(1.0, 1.0, factor(arg(0)?)?)
        }
        "scale3d" => {
            count(&[3])?;
            TransformFn::Scale(factor(arg(0)?)?, factor(arg(1)?)?, factor(arg(2)?)?)
        }
        "rotate" | "rotatez" => {
            count(&[1])?;
            TransformFn::Rotate(0.0, 0.0, 1.0, angle(0)?)
        }
        "rotatex" => {
            count(&[1])?;
            TransformFn::Rotate(1.0, 0.0, 0.0, angle(0)?)
        }
        "rotatey" => {
            count(&[1])?;
            TransformFn::Rotate(0.0, 1.0, 0.0, angle(0)?)
        }
        "rotate3d" => {
            count(&[4])?;
            TransformFn::Rotate(
                value::number(arg(0)?)?,
                value::number(arg(1)?)?,
                value::number(arg(2)?)?,
                angle(3)?,
            )
        }
        "skew" => {
            count(&[1, 2])?;
            let y = if n == 2 { angle(1)? } else { 0.0 };
            TransformFn::Skew(angle(0)?, y)
        }
        "skewx" => {
            count(&[1])?;
            TransformFn::Skew(angle(0)?, 0.0)
        }
        "skewy" => {
            count(&[1])?;
            TransformFn::Skew(0.0, angle(0)?)
        }
        "perspective" => {
            count(&[1])?;
            let a = arg(0)?;
            if a.ident() == Some("none") {
                TransformFn::Perspective(None)
            } else {
                let d = length(a)?;
                if let Calc::Length(l) = &d
                    && l.value < 0.0
                {
                    return Err(a.problem("a perspective can't be negative"));
                }
                TransformFn::Perspective(Some(d))
            }
        }
        _ => {
            return Err(t
                .problem(format!("`{f}()` is not a transform function"))
                .maybe_help(did_you_mean(f, FUNCTIONS)));
        }
    })
}

/// `translate`: `none`, or x, then y, then z.
fn translate(ts: &[T]) -> Result<Vec<TransformFn>, Problem> {
    Ok(match ts {
        [t] if t.ident() == Some("none") => Vec::new(),
        [x] => vec![TransformFn::Translate(lp(x)?, ZERO, ZERO)],
        [x, y] => vec![TransformFn::Translate(lp(x)?, lp(y)?, ZERO)],
        [x, y, z] => vec![TransformFn::Translate(lp(x)?, lp(y)?, length(z)?)],
        _ => {
            return Err(whole(
                ts,
                "`translate` takes `none` or one to three lengths",
            ));
        }
    })
}

/// `rotate`: `none`, an angle, or an axis (`x`, `y`, `z` or three numbers) and an angle.
fn rotate(ts: &[T]) -> Result<Vec<TransformFn>, Problem> {
    if let [t] = ts
        && t.ident() == Some("none")
    {
        return Ok(Vec::new());
    }
    // The angle has a unit (or is an expression of angles: `calc(45deg * -1)`); the axis is
    // keywords or numbers.
    let folded: Vec<T> = ts.iter().map(|t| value::folded(t).into_owned()).collect();
    let (angles, axis): (Vec<&T>, Vec<&T>) = folded.iter().partition(|t| matches!(t.tok, Tok::Dim(..)));
    let [a] = angles.as_slice() else {
        return Err(whole(
            ts,
            "`rotate` takes one angle, and an axis before or after it",
        ));
    };
    let deg = value::angle_deg(a)?;
    let (x, y, z) = match axis.as_slice() {
        [] => (0.0, 0.0, 1.0),
        [w] if w.ident() == Some("x") => (1.0, 0.0, 0.0),
        [w] if w.ident() == Some("y") => (0.0, 1.0, 0.0),
        [w] if w.ident() == Some("z") => (0.0, 0.0, 1.0),
        [x, y, z] => (value::number(x)?, value::number(y)?, value::number(z)?),
        _ => {
            return Err(whole(
                ts,
                "an axis of `rotate` is `x`, `y`, `z` or three numbers",
            ));
        }
    };
    Ok(vec![TransformFn::Rotate(x, y, z, deg)])
}

/// `scale`: `none`, or one to three factors.
fn scale(ts: &[T]) -> Result<Vec<TransformFn>, Problem> {
    Ok(match ts {
        [t] if t.ident() == Some("none") => Vec::new(),
        [x] => {
            let x = factor(x)?;
            vec![TransformFn::Scale(x, x, 1.0)]
        }
        [x, y] => vec![TransformFn::Scale(factor(x)?, factor(y)?, 1.0)],
        [x, y, z] => vec![TransformFn::Scale(factor(x)?, factor(y)?, factor(z)?)],
        _ => return Err(whole(ts, "`scale` takes `none` or one to three numbers")),
    })
}

/// `transform-origin`: a point (one or two values, keywords in either order) and a depth.
fn origin(ts: &[T]) -> Result<(BgPosition, Length), Problem> {
    const HELP: &str = "`transform-origin: top left`, `50% 100%`, `center center 20px`";
    let is_length =
        |t: &T| matches!(t.tok, Tok::Dim(..)) || matches!(t.tok, Tok::Number(n) if n == 0.0);
    let (point, z) = match ts {
        [_, _, z] if is_length(z) => (&ts[..2], Some(z)),
        [_, _, _, ..] => {
            return Err(whole(ts, "`transform-origin` takes a point and a depth").help(HELP));
        }
        _ => (ts, None),
    };
    let at = position(point).map_err(|p| p.help(HELP))?;
    let z = match z {
        Some(t) => value::length(t)?,
        None => Length::px(0.0),
    };
    Ok((at, z))
}

/// The longhands of the transform properties.
pub(crate) fn longhand(p: StyleProp, ts: &[T]) -> Result<Style, Problem> {
    use StyleProp as P;
    let one = || match ts {
        [t] => Ok(t),
        _ => Err(whole(
            ts,
            format!("`{}` takes one value", p.name().unwrap_or("?")),
        )),
    };
    let kw = |t: &T, names: &[&str]| {
        let w = t.ident().unwrap_or("");
        Problem::new(
            t.at,
            t.len,
            format!("`{w}` is not a value of `{}`", p.name().unwrap_or("?")),
        )
        .maybe_help(did_you_mean(w, names.iter().copied()))
    };
    Ok(match p {
        P::Transform => Style::Transforms(P::Transform, transform(ts)?),
        P::Translate => Style::Transforms(P::Translate, translate(ts)?),
        P::Rotate => Style::Transforms(P::Rotate, rotate(ts)?),
        P::Scale => Style::Transforms(P::Scale, scale(ts)?),
        P::TransformOrigin => {
            let (at, z) = origin(ts)?;
            Style::TransformOrigin(at, z)
        }
        P::PerspectiveOrigin => Style::PerspectiveOrigin(
            position(ts).map_err(|e| e.help("`perspective-origin: center`, `50% 0`"))?,
        ),
        P::Perspective => {
            let t = one()?;
            if t.ident() == Some("none") {
                Style::Perspective(None)
            } else {
                let l = value::length(t)
                    .map_err(|e| e.help("`perspective` takes `none` or a length: `800px`"))?;
                if l.value < 0.0 {
                    return Err(t.problem("a perspective can't be negative"));
                }
                Style::Perspective(Some(l))
            }
        }
        P::TransformBox => {
            let t = one()?;
            Style::TransformBox(match t.ident() {
                Some("fill-box" | "stroke-box" | "view-box" | "border-box") => {
                    TransformBox::BorderBox
                }
                Some("content-box") => TransformBox::ContentBox,
                _ => return Err(kw(t, &["border-box", "content-box"])),
            })
        }
        P::BackfaceVisibility => {
            let t = one()?;
            Style::BackfaceVisibility(
                t.ident()
                    .and_then(BackfaceVisibility::from_name)
                    .ok_or_else(|| kw(t, &["visible", "hidden"]))?,
            )
        }
        P::TransformStyle => {
            let t = one()?;
            Style::TransformStyle(
                t.ident()
                    .and_then(TransformStyle::from_name)
                    .ok_or_else(|| kw(t, &["flat", "preserve-3d"]))?,
            )
        }
        _ => return Err(whole(ts, "not a transform property")),
    })
}

#[cfg(all(test, feature = "compiler"))]
mod tests {
    use super::*;

    fn ts(text: &str) -> Vec<T> {
        crate::grammar::value::tokens(text).unwrap()
    }

    fn fns(text: &str) -> Vec<TransformFn> {
        transform(&ts(text)).unwrap_or_else(|e| panic!("{text}: {e:?}"))
    }

    #[test]
    fn every_function() {
        let all = fns(
            "matrix(1, 0, 0, 1, 10, 20) translate(50%, 10px) translateX(1rem) translateY(-5%) translateZ(10px) \
             translate3d(1px, 2px, 3px) scale(2) scale(50%, 2) scaleX(2) scaleY(2) scaleZ(2) scale3d(1, 2, 3) \
             rotate(45deg) rotateX(0.5turn) rotateY(90deg) rotateZ(1rad) rotate3d(1, 1, 0, 30deg) \
             skew(10deg) skew(10deg, 20deg) skewX(5deg) skewY(5deg) perspective(800px) perspective(none) \
             translate(calc(50% - 10px))",
        );
        assert_eq!(all.len(), 24);
        assert_eq!(
            all[1],
            TransformFn::Translate(Calc::Percent(50.0), Calc::Length(Length::px(10.0)), ZERO)
        );
        assert_eq!(all[7], TransformFn::Scale(0.5, 2.0, 1.0));
        assert_eq!(all[13], TransformFn::Rotate(1.0, 0.0, 0.0, 180.0));
        assert_eq!(all[22], TransformFn::Perspective(None));
        assert!(matches!(
            all[23],
            TransformFn::Translate(Calc::Sum(_), _, _)
        ));
        assert!(fns("none").is_empty());
        // Any number of functions.
        assert_eq!(fns(&vec!["rotate(1deg)"; 40].join(" ")).len(), 40);
    }

    #[test]
    fn the_individual_properties_and_origins() {
        let l =
            |p: StyleProp, t: &str| longhand(p, &ts(t)).unwrap_or_else(|e| panic!("{t}: {e:?}"));
        assert_eq!(
            l(StyleProp::Rotate, "y 180deg"),
            Style::Transforms(
                StyleProp::Rotate,
                vec![TransformFn::Rotate(0.0, 1.0, 0.0, 180.0)]
            )
        );
        assert_eq!(
            l(StyleProp::Rotate, "45deg 1 1 0"),
            Style::Transforms(
                StyleProp::Rotate,
                vec![TransformFn::Rotate(1.0, 1.0, 0.0, 45.0)]
            )
        );
        assert_eq!(
            l(StyleProp::Scale, "1.5"),
            Style::Transforms(StyleProp::Scale, vec![TransformFn::Scale(1.5, 1.5, 1.0)])
        );
        assert!(
            matches!(l(StyleProp::Translate, "10px 50%"), Style::Transforms(StyleProp::Translate, ref v) if v.len() == 1)
        );
        assert!(
            matches!(l(StyleProp::Translate, "none"), Style::Transforms(_, ref v) if v.is_empty())
        );
        let Style::TransformOrigin(at, z) = l(StyleProp::TransformOrigin, "top left 10px") else {
            panic!()
        };
        assert_eq!((at, z), (BgPosition::START, Length::px(10.0)));
        assert!(
            matches!(l(StyleProp::TransformOrigin, "bottom"), Style::TransformOrigin(at, _) if at.y.from_end)
        );
        assert_eq!(
            l(StyleProp::Perspective, "800px"),
            Style::Perspective(Some(Length::px(800.0)))
        );
        assert_eq!(
            l(StyleProp::TransformStyle, "preserve-3d"),
            Style::TransformStyle(TransformStyle::Preserve3d)
        );
        assert_eq!(
            l(StyleProp::TransformBox, "fill-box"),
            Style::TransformBox(TransformBox::BorderBox)
        );
    }

    #[test]
    fn mistakes_say_why() {
        let e = |t: &str| transform(&ts(t)).unwrap_err();
        assert!(e("rotat(1deg)").help.unwrap().contains("rotate"));
        assert!(
            e("translate(1px, 2px, 3px)")
                .message
                .contains("number of arguments")
        );
        assert!(e("translateZ(10%)").message.contains("not a percentage"));
        assert!(e("perspective(-1px)").message.contains("negative"));
        assert!(e("translate(1px 2px)").message.contains("commas"));
        assert!(longhand(StyleProp::Rotate, &ts("45deg 1 1")).is_err());
        assert!(
            longhand(StyleProp::BackfaceVisibility, &ts("hiden"))
                .unwrap_err()
                .help
                .unwrap()
                .contains("hidden")
        );
    }
}
