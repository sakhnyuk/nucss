//! Text: white space, wrapping, indents, spacing, decorations, selection (CSS Text 3 and 4, CSS
//! Text Decoration 4, CSS UI 4).

use css_schema::{
    LengthPercentage, Style, StyleProp, TabSize, TextOverflow, TextUnderlinePosition, TextWrapMode,
    TextWrapStyle, Thickness, UserSelect, VAlign, VerticalAlign, WhiteSpaceCollapse,
};

use crate::grammar::Problem;
use crate::grammar::value::{self, T, Tok};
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

const COLLAPSE: [&str; 5] = [
    "collapse",
    "preserve",
    "preserve-breaks",
    "preserve-spaces",
    "break-spaces",
];

/// `white-space`: a keyword of CSS Text 3 (`normal`, `pre`, `pre-wrap`, `pre-line`, `nowrap`,
/// `break-spaces`), or the two longhands' values in either order.
pub(crate) fn white_space(ts: &[T]) -> Result<Vec<Style>, Problem> {
    use TextWrapMode as M;
    use WhiteSpaceCollapse as C;
    let pair = |c: C, m: M| Ok(vec![Style::WhiteSpaceCollapse(c), Style::TextWrapMode(m)]);
    if let [t] = ts {
        match t.ident() {
            Some("normal") => return pair(C::Collapse, M::Wrap),
            Some("pre") => return pair(C::Preserve, M::Nowrap),
            Some("pre-wrap") => return pair(C::Preserve, M::Wrap),
            Some("pre-line") => return pair(C::PreserveBreaks, M::Wrap),
            Some("nowrap") => return pair(C::Collapse, M::Nowrap),
            Some("break-spaces") => return pair(C::BreakSpaces, M::Wrap),
            _ => {}
        }
    }
    let (mut collapse, mut mode) = (None, None);
    for t in ts {
        let w = t.ident().unwrap_or("");
        if let Some(c) = C::from_name(w) {
            if collapse.replace(c).is_some() {
                return Err(t.problem("`white-space` takes one way to collapse"));
            }
        } else if let Some(m) = M::from_name(w) {
            if mode.replace(m).is_some() {
                return Err(t.problem("`white-space` takes one wrapping mode"));
            }
        } else {
            return Err(t
                .problem(format!("`{w}` is not a value of `white-space`"))
                .maybe_help(did_you_mean(
                    w,
                    [
                        "normal",
                        "pre",
                        "pre-wrap",
                        "pre-line",
                        "nowrap",
                        "break-spaces",
                    ],
                )));
        }
    }
    pair(collapse.unwrap_or(C::Collapse), mode.unwrap_or(M::Wrap))
}

/// `text-wrap`: `text-wrap-mode` || `text-wrap-style`.
pub(crate) fn text_wrap(ts: &[T]) -> Result<Vec<Style>, Problem> {
    let (mut mode, mut style) = (None, None);
    for t in ts {
        let w = t.ident().unwrap_or("");
        if let Some(m) = TextWrapMode::from_name(w) {
            if mode.replace(m).is_some() {
                return Err(t.problem("`text-wrap` takes one mode"));
            }
        } else if let Some(s) = TextWrapStyle::from_name(w) {
            if style.replace(s).is_some() {
                return Err(t.problem("`text-wrap` takes one style"));
            }
        } else {
            return Err(t
                .problem(format!("`{w}` is not a value of `text-wrap`"))
                .maybe_help(did_you_mean(
                    w,
                    ["wrap", "nowrap", "balance", "pretty", "stable", "auto"],
                )));
        }
    }
    Ok(vec![
        Style::TextWrapMode(mode.unwrap_or(TextWrapMode::Wrap)),
        Style::TextWrapStyle(style.unwrap_or(TextWrapStyle::Auto)),
    ])
}

fn lp(t: &T, what: &str) -> Result<LengthPercentage, Problem> {
    value::length_percentage(t)?
        .map_err(|_| t.problem(format!("`calc()` in `{what}` isn't supported yet")))
}

/// A `text-decoration-thickness`: `auto`, `from-font`, a length or a percentage of `1em`, or
/// an expression of them.
pub(crate) fn thickness(t: &T) -> Result<Style, Problem> {
    if let Some(c) = value::text_calc(t, "text-decoration-thickness", true) {
        return Ok(Style::Calc(StyleProp::TextDecorationThickness, c?));
    }
    Ok(Style::TextDecorationThickness(match t.ident() {
        Some("auto") => Thickness::Auto,
        Some("from-font") => Thickness::FromFont,
        _ => {
            let v = lp(t, "text-decoration-thickness")?;
            let negative = match v {
                LengthPercentage::Length(l) => l.value < 0.0,
                LengthPercentage::Percent(p) => p < 0.0,
            };
            if negative {
                return Err(t.problem("a thickness can't be negative"));
            }
            Thickness::Length(v)
        }
    }))
}

/// The longhands of this module.
pub(crate) fn longhand(p: StyleProp, ts: &[T]) -> Result<Style, Problem> {
    use StyleProp as P;
    let name = p.name().unwrap_or("?");
    Ok(match p {
        P::WhiteSpaceCollapse => Style::WhiteSpaceCollapse(keyword(
            one(ts, name)?,
            name,
            WhiteSpaceCollapse::from_name,
            &COLLAPSE,
        )?),
        P::TextWrapMode => Style::TextWrapMode(keyword(
            one(ts, name)?,
            name,
            TextWrapMode::from_name,
            &["wrap", "nowrap"],
        )?),
        P::TextWrapStyle => Style::TextWrapStyle(keyword(
            one(ts, name)?,
            name,
            TextWrapStyle::from_name,
            &["auto", "balance", "pretty", "stable"],
        )?),
        P::TextOverflow => {
            let t = one(ts, name)?;
            if matches!(t.tok, Tok::Str(_)) {
                return Err(t
                    .problem("a string of `text-overflow` isn't supported yet")
                    .help("`text-overflow: ellipsis`"));
            }
            Style::TextOverflow(keyword(
                t,
                name,
                TextOverflow::from_name,
                &["clip", "ellipsis"],
            )?)
        }
        P::TextIndent => {
            let (mut v, mut hanging, mut each) = (None, false, false);
            for t in ts {
                match t.ident() {
                    Some("hanging") if !hanging => hanging = true,
                    Some("each-line") if !each => each = true,
                    _ if v.is_none() => {
                        v = Some(match value::text_calc(t, name, true) {
                            Some(c) => Err(c?),
                            None => Ok(lp(t, name)?),
                        });
                    }
                    _ => {
                        return Err(t
                            .problem("`text-indent` takes a length, then `hanging` and `each-line`")
                            .help("`text-indent: 2em hanging`"));
                    }
                }
            }
            let Some(v) = v else {
                return Err(whole(ts, "`text-indent` needs a length"));
            };
            match v {
                Ok(v) => Style::TextIndent(v, hanging, each),
                Err(c) => Style::TextIndentCalc(c, hanging, each),
            }
        }
        P::TextUnderlineOffset => {
            let t = one(ts, name)?;
            if let Some(c) = value::text_calc(t, name, true) {
                return Ok(Style::Calc(p, c?));
            }
            Style::TextUnderlineOffset(match t.ident() {
                Some("auto") => None,
                _ => Some(lp(t, name)?),
            })
        }
        P::TextDecorationThickness => thickness(one(ts, name)?)?,
        P::TextUnderlinePosition => {
            let t = one(ts, name)?;
            if matches!(t.ident(), Some("left" | "right")) {
                return Err(t
                    .problem("`left` and `right` are of vertical text, which nucss doesn't lay out")
                    .help("`text-underline-position: under`"));
            }
            Style::TextUnderlinePosition(keyword(
                t,
                name,
                TextUnderlinePosition::from_name,
                &["auto", "under"],
            )?)
        }
        P::TabSize => {
            let t = one(ts, name)?;
            Style::TabSize(match t.tok {
                Tok::Number(n) if n >= 0.0 => TabSize::Spaces(n),
                Tok::Number(_) => return Err(t.problem("a tab size can't be negative")),
                _ => {
                    let l = value::length(t)?;
                    if l.value < 0.0 {
                        return Err(t.problem("a tab size can't be negative"));
                    }
                    TabSize::Length(l)
                }
            })
        }
        P::WordSpacing => {
            let t = one(ts, name)?;
            if let Some(c) = value::text_calc(t, name, false) {
                return Ok(Style::Calc(p, c?));
            }
            Style::WordSpacing(match t.ident() {
                Some("normal") => None,
                _ => {
                    Some(value::length(t).map_err(|p| {
                        p.help("`word-spacing` takes `normal` or a length: `0.1em`")
                    })?)
                }
            })
        }
        // Of a span: CSS 2's keywords, or a shift up from the baseline.
        P::VerticalAlign => {
            let t = one(ts, name)?;
            Style::VerticalAlign(match t.ident() {
                Some(w) => VAlign::Keyword(
                    keyword(
                        t,
                        name,
                        VerticalAlign::from_name,
                        &[
                            "baseline",
                            "sub",
                            "super",
                            "text-top",
                            "text-bottom",
                            "middle",
                            "top",
                            "bottom",
                        ],
                    )
                    .map_err(|p| {
                        if w == "center" {
                            p.help("`vertical-align: middle`")
                        } else {
                            p
                        }
                    })?,
                ),
                None => VAlign::Shift(lp(t, name)?),
            })
        }
        P::UserSelect => Style::UserSelect(keyword(
            one(ts, name)?,
            name,
            UserSelect::from_name,
            &["auto", "text", "none", "all", "contain"],
        )?),
        _ => return Err(whole(ts, format!("`{name}` is not a text property"))),
    })
}

#[cfg(all(test, feature = "compiler"))]
mod tests {
    use super::*;
    use css_schema::Length;

    fn ts(text: &str) -> Vec<T> {
        crate::grammar::value::tokens(text).unwrap()
    }

    #[test]
    fn white_space_and_wrapping() {
        use TextWrapMode as M;
        use WhiteSpaceCollapse as C;
        let w = |t: &str| white_space(&ts(t)).unwrap();
        assert_eq!(
            w("pre"),
            [
                Style::WhiteSpaceCollapse(C::Preserve),
                Style::TextWrapMode(M::Nowrap)
            ]
        );
        assert_eq!(
            w("pre-line")[0],
            Style::WhiteSpaceCollapse(C::PreserveBreaks)
        );
        assert_eq!(
            w("nowrap preserve-spaces")[0],
            Style::WhiteSpaceCollapse(C::PreserveSpaces)
        );
        assert_eq!(
            text_wrap(&ts("balance")).unwrap()[1],
            Style::TextWrapStyle(TextWrapStyle::Balance)
        );
        assert!(white_space(&ts("pre pre")).is_err());
        assert_eq!(
            longhand(StyleProp::TextIndent, &ts("hanging 2em each-line")).unwrap(),
            Style::TextIndent(
                LengthPercentage::Length(Length {
                    value: 2.0,
                    unit: css_schema::LengthUnit::Em
                }),
                true,
                true
            )
        );
        assert_eq!(
            longhand(StyleProp::TabSize, &ts("4")).unwrap(),
            Style::TabSize(TabSize::Spaces(4.0))
        );
        assert!(
            longhand(StyleProp::TextOverflow, &ts("\"…\""))
                .unwrap_err()
                .message
                .contains("string")
        );
        assert_eq!(
            longhand(StyleProp::TextDecorationThickness, &ts("from-font")).unwrap(),
            Style::TextDecorationThickness(Thickness::FromFont)
        );
        assert_eq!(
            longhand(StyleProp::VerticalAlign, &ts("super")).unwrap(),
            Style::VerticalAlign(VAlign::Keyword(VerticalAlign::Super))
        );
        assert_eq!(
            longhand(StyleProp::VerticalAlign, &ts("-2px")).unwrap(),
            Style::VerticalAlign(VAlign::Shift(LengthPercentage::Length(Length::px(-2.0))))
        );
        assert!(
            longhand(StyleProp::VerticalAlign, &ts("center"))
                .unwrap_err()
                .help
                .unwrap()
                .contains("middle")
        );
        assert!(
            longhand(StyleProp::UserSelect, &ts("txt"))
                .unwrap_err()
                .help
                .unwrap()
                .contains("text")
        );
    }
}
