//! Layout behaviour: `overflow` per axis, `visibility`,
//! `pointer-events`, `cursor`, `overscroll-behavior`, and scroll snapping — `scroll-snap-type`,
//! `-align`, `-stop`, `scroll-padding` and `scroll-margin` with their shorthands.

use css_schema::{
    Cursor, Length, LengthPercentage, Overflow, OverscrollBehavior, PointerEvents, SnapAlign,
    SnapType, Style, StyleProp, Visibility,
};

use crate::grammar::Problem;
use crate::grammar::value::{self, T};
use crate::suggest::did_you_mean;

fn whole(ts: &[T], msg: impl Into<String>) -> Problem {
    let (at, end) = match (ts.first(), ts.last()) {
        (Some(a), Some(b)) => (a.at, b.at + b.len),
        _ => (0, 1),
    };
    Problem::new(at, end.saturating_sub(at).max(1), msg)
}

fn one<'a>(ts: &'a [T], what: &str) -> Result<&'a T, Problem> {
    match ts {
        [t] => Ok(t),
        _ => Err(whole(ts, format!("`{what}` takes one value"))),
    }
}

fn keyword<K>(
    t: &T,
    what: &str,
    from: fn(&str) -> Option<K>,
    names: &[&str],
) -> Result<K, Problem> {
    let w = t.ident().unwrap_or("");
    from(w).ok_or_else(|| {
        t.problem(format!("`{w}` is not a value of `{what}`"))
            .maybe_help(did_you_mean(w, names.iter().copied()))
    })
}

/// One axis of `overflow`: CSS's `auto` is `scroll` — a component that doesn't scroll clips
/// as `hidden`.
fn overflow_axis(t: &T, what: &str) -> Result<Overflow, Problem> {
    if t.ident() == Some("auto") {
        return Ok(Overflow::Scroll);
    }
    keyword(
        t,
        what,
        Overflow::from_name,
        &["visible", "hidden", "clip", "scroll", "auto"],
    )
}

/// `overflow`: one value for both axes, or x then y.
pub(crate) fn overflow(ts: &[T]) -> Result<Vec<Style>, Problem> {
    let (x, y) = match ts {
        [a] => (a, a),
        [a, b] => (a, b),
        _ => return Err(whole(ts, "`overflow` takes one or two values: x, then y")),
    };
    Ok(vec![
        Style::Overflow(overflow_axis(x, "overflow")?),
        Style::OverflowY(overflow_axis(y, "overflow")?),
    ])
}

/// `overscroll-behavior`: one value for both axes, or x then y.
pub(crate) fn overscroll(ts: &[T]) -> Result<Vec<Style>, Problem> {
    let (x, y) = match ts {
        [a] => (a, a),
        [a, b] => (a, b),
        _ => return Err(whole(ts, "`overscroll-behavior` takes one or two values")),
    };
    let k = |t: &T| {
        keyword(
            t,
            "overscroll-behavior",
            OverscrollBehavior::from_name,
            &["auto", "contain", "none"],
        )
    };
    Ok(vec![
        Style::OverscrollBehaviorX(k(x)?),
        Style::OverscrollBehaviorY(k(y)?),
    ])
}

const PADDING: [StyleProp; 4] = [
    StyleProp::ScrollPaddingTop,
    StyleProp::ScrollPaddingRight,
    StyleProp::ScrollPaddingBottom,
    StyleProp::ScrollPaddingLeft,
];
const MARGIN: [StyleProp; 4] = [
    StyleProp::ScrollMarginTop,
    StyleProp::ScrollMarginRight,
    StyleProp::ScrollMarginBottom,
    StyleProp::ScrollMarginLeft,
];

fn padding(t: &T) -> Result<Option<LengthPercentage>, Problem> {
    if t.ident() == Some("auto") {
        return Ok(None);
    }
    let v = value::length_percentage(t)?
        .map_err(|_| t.problem("`calc()` in a scroll padding isn't supported yet"))?;
    let negative = match v {
        LengthPercentage::Length(l) => l.value < 0.0,
        LengthPercentage::Percent(p) => p < 0.0,
    };
    if negative {
        return Err(t.problem("a scroll padding can't be negative"));
    }
    Ok(Some(v))
}

fn margin(t: &T) -> Result<Length, Problem> {
    value::length(t).map_err(|p| p.help("a scroll margin is a length: `8px`"))
}

/// The sides of a 1–4 value shorthand, or of an `-inline` / `-block` pair.
fn spread<'a>(ts: &'a [T], what: &str) -> Result<[&'a T; 4], Problem> {
    Ok(match ts {
        [a] => [a, a, a, a],
        [a, b] => [a, b, a, b],
        [a, b, c] => [a, b, c, b],
        [a, b, c, d] => [a, b, c, d],
        _ => return Err(whole(ts, format!("`{what}` takes one to four values"))),
    })
}

/// The shorthands of scroll padding and margin: `scroll-padding`, `-inline`, `-block` and
/// `scroll-margin`'s; `None` for another name.
pub(crate) fn shorthand(name: &str, ts: &[T]) -> Option<Result<Vec<Style>, Problem>> {
    let (is_padding, targets): (bool, &[StyleProp]) = match name {
        "scroll-padding" => (true, &PADDING),
        "scroll-padding-inline" => (
            true,
            &[
                StyleProp::ScrollPaddingInlineStart,
                StyleProp::ScrollPaddingInlineEnd,
            ],
        ),
        "scroll-padding-block" => (
            true,
            &[StyleProp::ScrollPaddingTop, StyleProp::ScrollPaddingBottom],
        ),
        "scroll-margin" => (false, &MARGIN),
        "scroll-margin-inline" => (
            false,
            &[
                StyleProp::ScrollMarginInlineStart,
                StyleProp::ScrollMarginInlineEnd,
            ],
        ),
        "scroll-margin-block" => (
            false,
            &[StyleProp::ScrollMarginTop, StyleProp::ScrollMarginBottom],
        ),
        _ => return None,
    };
    Some((|| {
        let values: Vec<&T> = if targets.len() == 4 {
            spread(ts, name)?.to_vec()
        } else {
            match ts {
                [a] => vec![a, a],
                [a, b] => vec![a, b],
                _ => return Err(whole(ts, format!("`{name}` takes one or two values"))),
            }
        };
        let mut out = Vec::new();
        for (&p, t) in targets.iter().zip(values) {
            out.push(if is_padding {
                Style::ScrollPadding(p, padding(t)?)
            } else {
                Style::ScrollMargin(p, margin(t)?)
            });
        }
        Ok(out)
    })())
}

/// The longhands of the behaviour properties (`visibility`, `pointer-events`, `cursor`,
/// `user-select`, …).
pub(crate) fn longhand(p: StyleProp, ts: &[T]) -> Result<Style, Problem> {
    use StyleProp as P;
    let name = p.name().unwrap_or("?");
    Ok(match p {
        P::OverflowX => Style::Overflow(overflow_axis(one(ts, name)?, name)?),
        P::OverflowY => Style::OverflowY(overflow_axis(one(ts, name)?, name)?),
        P::Visibility => Style::Visibility(keyword(
            one(ts, name)?,
            name,
            Visibility::from_name,
            &["visible", "hidden", "collapse"],
        )?),
        P::PointerEvents => {
            let t = one(ts, name)?;
            // The SVG values are of SVG content: a view is `auto` or `none`.
            Style::PointerEvents(keyword(
                t,
                name,
                PointerEvents::from_name,
                &["auto", "none"],
            )?)
        }
        P::Cursor => {
            // A list of images and a keyword: no image cursors yet, the keyword is what's left.
            let t = ts
                .last()
                .ok_or_else(|| Problem::new(0, 1, "`cursor` needs a value"))?;
            if ts.len() > 1 || matches!(&t.tok, value::Tok::Func(f, _) if f == "url") {
                return Err(whole(ts, "a cursor image isn't supported yet")
                    .help("name a pointer shape: `pointer`, `text`, `grab`"));
            }
            Style::Cursor(keyword(
                t,
                name,
                Cursor::from_name,
                &Cursor::ALL
                    .iter()
                    .filter_map(|k| k.name())
                    .collect::<Vec<_>>(),
            )?)
        }
        P::OverscrollBehaviorX | P::OverscrollBehaviorY => {
            let k = keyword(
                one(ts, name)?,
                name,
                OverscrollBehavior::from_name,
                &["auto", "contain", "none"],
            )?;
            if p == P::OverscrollBehaviorX {
                Style::OverscrollBehaviorX(k)
            } else {
                Style::OverscrollBehaviorY(k)
            }
        }
        P::ScrollSnapType => snap_type(ts)?,
        P::ScrollSnapAlign => {
            let k = |t: &T| {
                keyword(
                    t,
                    name,
                    SnapAlign::from_name,
                    &["none", "start", "end", "center"],
                )
            };
            match ts {
                [a] => {
                    let a = k(a)?;
                    Style::ScrollSnapAlign(a, a)
                }
                [a, b] => Style::ScrollSnapAlign(k(a)?, k(b)?),
                _ => return Err(whole(ts, "`scroll-snap-align` takes one or two values")),
            }
        }
        P::ScrollSnapStop => {
            let t = one(ts, name)?;
            Style::ScrollSnapStop(match t.ident() {
                Some("always") => true,
                Some("normal") => false,
                _ => return Err(t.problem("`scroll-snap-stop` is `normal` or `always`")),
            })
        }
        _ if PADDING.contains(&p)
            || matches!(
                p,
                P::ScrollPaddingInlineStart | P::ScrollPaddingInlineEnd
            ) =>
        {
            Style::ScrollPadding(p, padding(one(ts, name)?)?)
        }
        _ if MARGIN.contains(&p)
            || matches!(p, P::ScrollMarginInlineStart | P::ScrollMarginInlineEnd) =>
        {
            Style::ScrollMargin(p, margin(one(ts, name)?)?)
        }
        _ => return Err(whole(ts, format!("`{name}` is not a behaviour property"))),
    })
}

/// `scroll-snap-type: none | [x | y | block | inline | both] [mandatory | proximity]?`.
fn snap_type(ts: &[T]) -> Result<Style, Problem> {
    const HELP: &str = "`scroll-snap-type: x mandatory`, `y proximity`, `both`, `none`";
    let (axis, strictness) = match ts {
        [a] if a.ident() == Some("none") => return Ok(Style::ScrollSnapType(None)),
        [a] => (a, None),
        [a, b] => (a, Some(b)),
        _ => return Err(whole(ts, "`scroll-snap-type` takes an axis and a strictness").help(HELP)),
    };
    let (x, y) = match axis.ident() {
        Some("x" | "inline") => (true, false),
        Some("y" | "block") => (false, true),
        Some("both") => (true, true),
        _ => {
            return Err(axis
                .problem("an axis of `scroll-snap-type` is `x`, `y`, `block`, `inline` or `both`")
                .help(HELP));
        }
    };
    let mandatory = match strictness.map(|t| (t, t.ident())) {
        None => false,
        Some((_, Some("proximity"))) => false,
        Some((_, Some("mandatory"))) => true,
        Some((t, _)) => {
            return Err(t
                .problem("a strictness is `mandatory` or `proximity`")
                .help(HELP));
        }
    };
    Ok(Style::ScrollSnapType(Some(SnapType { x, y, mandatory })))
}

#[cfg(all(test, feature = "compiler"))]
mod tests {
    use super::*;

    fn ts(text: &str) -> Vec<T> {
        crate::grammar::value::tokens(text).unwrap()
    }

    #[test]
    fn behaviour_and_snapping() {
        assert_eq!(
            overflow(&ts("hidden auto")).unwrap(),
            [
                Style::Overflow(Overflow::Hidden),
                Style::OverflowY(Overflow::Scroll)
            ]
        );
        assert_eq!(
            longhand(StyleProp::ScrollSnapType, &ts("x mandatory")).unwrap(),
            Style::ScrollSnapType(Some(SnapType {
                x: true,
                y: false,
                mandatory: true
            }))
        );
        assert_eq!(
            longhand(StyleProp::ScrollSnapAlign, &ts("start center")).unwrap(),
            Style::ScrollSnapAlign(SnapAlign::Start, SnapAlign::Center)
        );
        assert_eq!(
            shorthand("scroll-padding-inline", &ts("16px 8px"))
                .unwrap()
                .unwrap(),
            [
                Style::ScrollPadding(
                    StyleProp::ScrollPaddingInlineStart,
                    Some(LengthPercentage::Length(Length::px(16.0)))
                ),
                Style::ScrollPadding(
                    StyleProp::ScrollPaddingInlineEnd,
                    Some(LengthPercentage::Length(Length::px(8.0)))
                ),
            ]
        );
        assert_eq!(
            shorthand("scroll-margin", &ts("4px"))
                .unwrap()
                .unwrap()
                .len(),
            4
        );
        assert_eq!(
            longhand(StyleProp::Cursor, &ts("pointer")).unwrap(),
            Style::Cursor(Cursor::Pointer)
        );
        assert!(longhand(StyleProp::Cursor, &ts("url(\"a.png\"), pointer")).is_err());
        assert!(longhand(StyleProp::ScrollSnapType, &ts("z")).is_err());
        assert!(
            longhand(StyleProp::Visibility, &ts("hiden"))
                .unwrap_err()
                .help
                .unwrap()
                .contains("hidden")
        );
        assert!(longhand(StyleProp::PointerEvents, &ts("painted")).is_err());
    }
}
