//! Properties: names, shorthands and the values of each longhand.

use std::borrow::Cow;

use css_schema::{
    AlignContent, AlignItems, AlignSelf, Appearance, BoxShadow, BoxSizing, Color, CornerShape,
    Dimension, Display, FlexDirection, FlexWrap, FontFamilyName, FontSize, FontStyle, FontWeight,
    GridAutoFlow, Hyphens, Length, LengthPercentage, Limits, LineHeight, OverflowWrap, Position,
    Style, StyleProp, TextAlign, TextDecorationLine, TextDecorationStyle, TextTransform,
    TransitionTarget, WordBreak,
};

use crate::grammar::Problem;
use crate::grammar::background;
use crate::grammar::behaviour;
use crate::grammar::grid;
use crate::grammar::text;
use crate::grammar::transform;
use crate::grammar::value::{self, T, Tok};
use crate::suggest::did_you_mean;

/// What a property name is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Prop {
    Long(StyleProp),
    Short(&'static str),
}

pub(crate) const SHORTHANDS: &[&str] = &[
    "mask",
    "padding",
    "margin",
    "inset",
    "gap",
    "flex",
    "font",
    "border",
    "border-top",
    "border-right",
    "border-bottom",
    "border-left",
    "border-width",
    "border-color",
    "border-radius",
    "border-style",
    "outline",
    "background",
    "background-position",
    "text-decoration",
    "font-variant",
    "white-space",
    "text-wrap",
    "word-wrap",
    "transition",
    "animation",
    "animation-range",
    "scroll-timeline",
    "view-timeline",
    "padding-inline",
    "padding-block",
    "padding-inline-start",
    "padding-inline-end",
    "padding-block-start",
    "padding-block-end",
    "margin-inline",
    "margin-block",
    "margin-inline-start",
    "margin-inline-end",
    "margin-block-start",
    "margin-block-end",
    "inset-inline",
    "inset-block",
    "border-inline",
    "border-block",
    "border-inline-start",
    "border-inline-end",
    "border-block-start",
    "border-block-end",
    "border-inline-color",
    "border-block-color",
    "border-inline-width",
    "border-block-width",
    "border-inline-style",
    "border-block-style",
    "container",
    "overflow",
    "overscroll-behavior",
    "scroll-padding",
    "scroll-padding-inline",
    "scroll-padding-block",
    "scroll-margin",
    "scroll-margin-inline",
    "scroll-margin-block",
    "grid-row",
    "grid-column",
    "grid-area",
    "grid-template",
    "grid",
    "place-items",
    "place-self",
    "place-content",
];

/// CSS properties the compiler knows but leaves out, with why.
const DEFERRED: &[(&str, &str)] = &[
    (
        "direction",
        "`direction` isn't supported yet: layout is left to right",
    ),
    (
        "view-transition-class",
        "`view-transition-class` is not in this version: shared elements are named with \
         `view-transition-name` and zoom on navigation",
    ),
];

/// React Native names with no camelCase twin in CSS.
const RN: &[(&str, &str)] = &[
    ("marginHorizontal", "margin-inline"),
    ("marginVertical", "margin-block"),
    ("paddingHorizontal", "padding-inline"),
    ("paddingVertical", "padding-block"),
    ("shadowColor", "box-shadow"),
    ("elevation", "box-shadow"),
    ("tintColor", "accent-color"),
    ("numberOfLines", "line-clamp"),
];

fn every_name() -> impl Iterator<Item = &'static str> {
    StyleProp::ALL
        .iter()
        .filter_map(|p| p.name())
        .chain(SHORTHANDS.iter().copied())
}

/// The CSS name of a camelCase name, as React Native writes styles: `fontSize` → `font-size`.
pub fn kebab(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    for c in name.chars() {
        if c.is_ascii_uppercase() {
            out.push('-');
            out.push(c.to_ascii_lowercase());
        } else {
            out.push(c);
        }
    }
    out
}

/// Fast shorthand lookup matching [`SHORTHANDS`].
fn shorthand_name(name: &str) -> Option<&'static str> {
    Some(match name {
        "mask" => "mask",
        "padding" => "padding",
        "margin" => "margin",
        "inset" => "inset",
        "gap" => "gap",
        "flex" => "flex",
        "font" => "font",
        "border" => "border",
        "border-top" => "border-top",
        "border-right" => "border-right",
        "border-bottom" => "border-bottom",
        "border-left" => "border-left",
        "border-width" => "border-width",
        "border-color" => "border-color",
        "border-radius" => "border-radius",
        "border-style" => "border-style",
        "outline" => "outline",
        "background" => "background",
        "background-position" => "background-position",
        "text-decoration" => "text-decoration",
        "font-variant" => "font-variant",
        "white-space" => "white-space",
        "text-wrap" => "text-wrap",
        "word-wrap" => "word-wrap",
        "transition" => "transition",
        "animation" => "animation",
        "animation-range" => "animation-range",
        "scroll-timeline" => "scroll-timeline",
        "view-timeline" => "view-timeline",
        "padding-inline" => "padding-inline",
        "padding-block" => "padding-block",
        "padding-inline-start" => "padding-inline-start",
        "padding-inline-end" => "padding-inline-end",
        "padding-block-start" => "padding-block-start",
        "padding-block-end" => "padding-block-end",
        "margin-inline" => "margin-inline",
        "margin-block" => "margin-block",
        "margin-inline-start" => "margin-inline-start",
        "margin-inline-end" => "margin-inline-end",
        "margin-block-start" => "margin-block-start",
        "margin-block-end" => "margin-block-end",
        "inset-inline" => "inset-inline",
        "inset-block" => "inset-block",
        "border-inline" => "border-inline",
        "border-block" => "border-block",
        "border-inline-start" => "border-inline-start",
        "border-inline-end" => "border-inline-end",
        "border-block-start" => "border-block-start",
        "border-block-end" => "border-block-end",
        "border-inline-color" => "border-inline-color",
        "border-block-color" => "border-block-color",
        "border-inline-width" => "border-inline-width",
        "border-block-width" => "border-block-width",
        "border-inline-style" => "border-inline-style",
        "border-block-style" => "border-block-style",
        "container" => "container",
        "overflow" => "overflow",
        "overscroll-behavior" => "overscroll-behavior",
        "scroll-padding" => "scroll-padding",
        "scroll-padding-inline" => "scroll-padding-inline",
        "scroll-padding-block" => "scroll-padding-block",
        "scroll-margin" => "scroll-margin",
        "scroll-margin-inline" => "scroll-margin-inline",
        "scroll-margin-block" => "scroll-margin-block",
        "grid-row" => "grid-row",
        "grid-column" => "grid-column",
        "grid-area" => "grid-area",
        "grid-template" => "grid-template",
        "grid" => "grid",
        "place-items" => "place-items",
        "place-self" => "place-self",
        "place-content" => "place-content",
        _ => return None,
    })
}

/// A flow-relative longhand as the physical one it is here. nucss lays out left to right
/// and top to bottom only (there is no `direction` or `writing-mode`), so the inline axis is
/// the horizontal one and starts at the left, the block axis the vertical one from the top
/// (CSS Logical Properties 1 §2). The two-sided shorthands (`border-inline-color`,
/// `margin-inline`) are with the other shorthands.
fn logical(name: &str) -> Option<StyleProp> {
    use StyleProp as P;
    Some(match name {
        "inline-size" => P::Width,
        "block-size" => P::Height,
        "min-inline-size" => P::MinWidth,
        "max-inline-size" => P::MaxWidth,
        "min-block-size" => P::MinHeight,
        "max-block-size" => P::MaxHeight,
        "inset-inline-start" => P::Left,
        "inset-inline-end" => P::Right,
        "inset-block-start" => P::Top,
        "inset-block-end" => P::Bottom,
        "border-inline-start-color" => P::BorderLeftColor,
        "border-inline-end-color" => P::BorderRightColor,
        "border-block-start-color" => P::BorderTopColor,
        "border-block-end-color" => P::BorderBottomColor,
        "border-inline-start-width" => P::BorderLeftWidth,
        "border-inline-end-width" => P::BorderRightWidth,
        "border-block-start-width" => P::BorderTopWidth,
        "border-block-end-width" => P::BorderBottomWidth,
        "border-inline-start-style" => P::BorderLeftStyle,
        "border-inline-end-style" => P::BorderRightStyle,
        "border-block-start-style" => P::BorderTopStyle,
        "border-block-end-style" => P::BorderBottomStyle,
        // The corners are named block side first, then inline side.
        "border-start-start-radius" => P::BorderTopLeftRadius,
        "border-start-end-radius" => P::BorderTopRightRadius,
        "border-end-start-radius" => P::BorderBottomLeftRadius,
        "border-end-end-radius" => P::BorderBottomRightRadius,
        "scroll-margin-inline-start" => P::ScrollMarginLeft,
        "scroll-margin-inline-end" => P::ScrollMarginRight,
        "scroll-margin-block-start" => P::ScrollMarginTop,
        "scroll-margin-block-end" => P::ScrollMarginBottom,
        "scroll-padding-inline-start" => P::ScrollPaddingLeft,
        "scroll-padding-inline-end" => P::ScrollPaddingRight,
        "scroll-padding-block-start" => P::ScrollPaddingTop,
        "scroll-padding-block-end" => P::ScrollPaddingBottom,
        _ => return None,
    })
}

/// A property by name; the problem is at an offset of the name.
pub(crate) fn lookup(name: &str) -> Result<Prop, Problem> {
    let lower: Cow<'_, str> = if name.bytes().any(|b| b.is_ascii_uppercase()) {
        Cow::Owned(name.to_ascii_lowercase())
    } else {
        Cow::Borrowed(name)
    };
    let lower = lower.as_ref();
    if let Some(p) = StyleProp::from_name(lower) {
        return Ok(Prop::Long(p));
    }
    if let Some(s) = shorthand_name(lower) {
        return Ok(Prop::Short(s));
    }
    // Flow-relative longhands only need checking for names containing logical axis/edge words.
    if (lower.contains("inline")
        || lower.contains("block")
        || lower.contains("-start-")
        || lower.contains("-end-"))
        && let Some(physical) = logical(lower)
    {
        return Ok(Prop::Long(physical));
    }
    // `font-stretch` is the legacy name of `font-width` (CSS Fonts 4), plus prefixed aliases
    // browsers still take (nucss: CSS as utility frameworks emit it).
    match lower {
        "font-stretch" => return Ok(Prop::Long(StyleProp::FontWidth)),
        "-webkit-line-clamp" => return Ok(Prop::Long(StyleProp::LineClamp)),
        "-webkit-backdrop-filter" => return Ok(Prop::Long(StyleProp::BackdropFilter)),
        "-webkit-text-decoration" => return Ok(Prop::Short("text-decoration")),
        _ => {}
    }
    // A property the schema names but this compiler doesn't take yet keeps its hint.
    if let Some((_, why)) = DEFERRED.iter().find(|(n, _)| *n == lower) {
        return Err(Problem::new(0, name.len(), *why));
    }
    let bad = Problem::new(0, name.len(), format!("unknown property `{name}`"));
    if let Some((_, css)) = RN.iter().find(|(n, _)| *n == name) {
        return Err(bad.help(format!("this is React Native's name: CSS has `{css}`")));
    }
    if name.bytes().any(|b| b.is_ascii_uppercase()) {
        let k = kebab(name);
        if lookup(&k).is_ok() {
            return Err(bad.help(format!("CSS names are kebab-case: `{k}`")));
        }
    }
    Err(bad.maybe_help(did_you_mean(lower, every_name())))
}

/// The whole value, for problems about it.
fn whole(ts: &[T]) -> Problem {
    match (ts.first(), ts.last()) {
        (Some(a), Some(b)) => Problem::new(a.at, (b.at + b.len).saturating_sub(a.at), ""),
        _ => Problem::new(0, 1, ""),
    }
}

fn whole_msg(ts: &[T], msg: impl Into<String>) -> Problem {
    let mut p = whole(ts);
    p.message = msg.into();
    p
}

fn single<'a>(ts: &'a [T], what: &str) -> Result<&'a T, Problem> {
    match ts {
        [t] => Ok(t),
        [] => Err(Problem::new(0, 1, format!("`{what}` needs a value"))),
        [_, extra, ..] => Err(extra.problem(format!("`{what}` takes one value"))),
    }
}

/// A keyword of a code enum, with did-you-mean over its names.
fn keyword<K: Copy>(
    t: &T,
    prop: &str,
    from: fn(&str) -> Option<K>,
    all: impl Iterator<Item = &'static str>,
) -> Result<K, Problem> {
    let Some(i) = t.ident() else {
        return Err(t.problem(format!("`{prop}` takes a keyword")));
    };
    from(i).ok_or_else(|| {
        t.problem(format!("`{i}` is not a value of `{prop}`"))
            .maybe_help(did_you_mean(i, all))
    })
}

macro_rules! kw {
    ($t:expr, $prop:expr, $ty:ident) => {
        keyword(
            $t,
            $prop,
            $ty::from_name,
            $ty::ALL.iter().filter_map(|k| k.name()),
        )
    };
}

fn lp(p: StyleProp, t: &T, make: fn(LengthPercentage) -> Style) -> Result<Style, Problem> {
    Ok(match value::length_percentage(t)? {
        Ok(v) => make(v),
        Err(c) => Style::Calc(p, c),
    })
}

fn dim(p: StyleProp, t: &T, make: fn(Dimension) -> Style) -> Result<Style, Problem> {
    let none_ok = matches!(p, StyleProp::MaxWidth | StyleProp::MaxHeight);
    Ok(match value::dimension(t, none_ok)? {
        Ok(v) => make(v),
        Err(c) => Style::Calc(p, c),
    })
}

/// A size, a smallest or largest size, or a flex basis: what [`dim`] reads, or a sizing keyword
/// (CSS Sizing 3 §3.2: `min-content`, `max-content`, `fit-content`, `fit-content(<length-
/// percentage>)`; CSS Sizing 4's `stretch` and its legacy name `-webkit-fill-available`).
fn size(p: StyleProp, t: &T, make: fn(Dimension) -> Style) -> Result<Style, Problem> {
    let keyword = match &t.tok {
        Tok::Ident(i) => match i.to_ascii_lowercase().as_str() {
            "min-content" => Some(Dimension::MinContent),
            "max-content" => Some(Dimension::MaxContent),
            "fit-content" => Some(Dimension::FitContent),
            "stretch" | "-webkit-fill-available" => Some(Dimension::Stretch),
            _ => None,
        },
        Tok::Func(f, _) if f.eq_ignore_ascii_case("calc-size") => {
            return match value::calc_size(t)? {
                (value::SizeBasisOf::Length(c), ..) => Ok(Style::Calc(p, c)),
                (value::SizeBasisOf::Keyword(_), ..)
                    if !matches!(p, StyleProp::Width | StyleProp::Height) =>
                {
                    Err(t.problem(format!(
                        "`calc-size()` of a size keyword in `{}` isn't supported yet: in `width` and `height` only",
                        p.name().unwrap_or("?")
                    )))
                }
                (value::SizeBasisOf::Keyword(b), k, plus) => Ok(Style::CalcSize(p, b, k, plus)),
            };
        }
        Tok::Func(f, args) if f.eq_ignore_ascii_case("fit-content") => {
            let (Some([limit]), 1) = (args.first().map(Vec::as_slice), args.len()) else {
                return Err(t.problem("`fit-content()` takes one length or percentage"));
            };
            match value::length_percentage(limit)? {
                Ok(v) => Some(Dimension::FitContentOf(v)),
                Err(c) => return Ok(Style::FitContentCalc(p, c)),
            }
        }
        _ => None,
    };
    match keyword {
        Some(k) => Ok(make(k)),
        None => dim(p, t, make),
    }
}

fn border_width(t: &T) -> Result<Length, Problem> {
    let l = match t.ident() {
        Some("thin") => Length::px(1.0),
        Some("medium") => Length::px(3.0),
        Some("thick") => Length::px(5.0),
        _ => value::length(t)?,
    };
    if l.value < 0.0 {
        return Err(t.problem("a width can't be negative"));
    }
    Ok(l)
}

/// A `border-*-style` (`outline`: `auto`, and no `hidden`).
fn line_style(t: &T, outline: bool) -> Result<css_schema::LineStyle, Problem> {
    use css_schema::LineStyle as L;
    let word = t.ident().unwrap_or("");
    match L::from_name(word) {
        Some(L::Auto) if !outline => Err(t
            .problem("`auto` is a value of `outline-style`")
            .help("a border is `solid`, `dashed`, `dotted`, `double`, `groove`, `ridge`, `inset`, `outset`, `none` or `hidden`")),
        Some(L::Hidden) if outline => Err(t.problem("an outline is not `hidden`: write `none`")),
        Some(s) => Ok(s),
        None => Err(t
            .problem(format!("`{word}` is not a line style"))
            .maybe_help(did_you_mean(word, L::ALL.iter().filter_map(|k| k.name())))),
    }
}

/// One radius of a corner: a length, a percentage of the box's width or height, or an
/// expression of them.
fn radius(t: &T) -> Result<Result<LengthPercentage, css_schema::Calc>, Problem> {
    let negative = || t.problem("a radius can't be negative");
    match &t.tok {
        Tok::Pct(p) if *p < 0.0 => Err(negative()),
        Tok::Pct(p) => Ok(Ok(LengthPercentage::Percent(*p))),
        Tok::Func(f, _) if value::is_calc(f) => {
            let c = value::calc(t)?;
            if reads_env(&c) {
                return Err(t
                    .problem("`env()` in a radius isn't supported yet")
                    .help("a radius is a length, a percentage or `calc()` of them"));
            }
            Ok(Err(c))
        }
        Tok::Func(..) => Err(t.problem("a radius takes a length, a percentage or `calc()`")),
        _ => {
            let l = value::length(t)?;
            if l.value < 0.0 {
                return Err(negative());
            }
            Ok(Ok(LengthPercentage::Length(l)))
        }
    }
}

fn reads_env(c: &css_schema::Calc) -> bool {
    use css_schema::Calc as C;
    match c {
        C::Env { .. } => true,
        C::Sum(v) | C::Min(v) | C::Max(v) => v.iter().any(reads_env),
        C::Scale(e, _) => reads_env(e),
        C::Length(_) | C::Percent(_) => false,
    }
}

fn as_calc(v: Result<LengthPercentage, css_schema::Calc>) -> css_schema::Calc {
    match v {
        Ok(LengthPercentage::Length(l)) => css_schema::Calc::Length(l),
        Ok(LengthPercentage::Percent(p)) => css_schema::Calc::Percent(p),
        Err(c) => c,
    }
}

/// The declaration of one corner: the horizontal radius and, when it is given
/// and differs, the vertical one. One length stays the plain declaration of that corner; an
/// expression makes the corner's radii expressions.
fn corner(
    p: StyleProp,
    h: Result<LengthPercentage, css_schema::Calc>,
    v: Option<Result<LengthPercentage, css_schema::Calc>>,
) -> Style {
    let v = v.unwrap_or_else(|| h.clone());
    match (h, v) {
        (Ok(h), Ok(v)) => match h {
            LengthPercentage::Length(l) if v == h => match p {
                StyleProp::BorderTopLeftRadius => Style::BorderTopLeftRadius(l),
                StyleProp::BorderTopRightRadius => Style::BorderTopRightRadius(l),
                StyleProp::BorderBottomRightRadius => Style::BorderBottomRightRadius(l),
                _ => Style::BorderBottomLeftRadius(l),
            },
            _ => Style::Radius(p, h, v),
        },
        (h, v) => Style::RadiusCalc(p, as_calc(h), as_calc(v)),
    }
}

const CORNERS: [StyleProp; 4] = [
    StyleProp::BorderTopLeftRadius,
    StyleProp::BorderTopRightRadius,
    StyleProp::BorderBottomRightRadius,
    StyleProp::BorderBottomLeftRadius,
];

/// `font-size`: a length, a text style role, or an expression of lengths and percentages of
/// the parent's font size.
fn font_size(t: &T) -> Result<Style, Problem> {
    if let Some(c) = value::text_calc(t, "font-size", true) {
        return Ok(Style::Calc(StyleProp::FontSize, c?));
    }
    Ok(Style::FontSize(value::font_size(t)?))
}

/// `line-height`, or an expression of lengths and percentages of the font size; one of numbers
/// alone is a number.
fn line_height_style(t: &T) -> Result<Style, Problem> {
    if let Some(c) = value::text_calc(t, "line-height", true) {
        return Ok(Style::Calc(StyleProp::LineHeight, c?));
    }
    Ok(Style::LineHeight(line_height(&value::folded(t))?))
}

/// `line-height`: `normal`, a number, a length or a percentage, none of them negative.
fn line_height(t: &T) -> Result<LineHeight, Problem> {
    let negative = || t.problem("a line height can't be negative");
    Ok(match &t.tok {
        _ if t.ident() == Some("normal") => LineHeight::Normal,
        Tok::Number(n) if *n < 0.0 => return Err(negative()),
        Tok::Number(n) => LineHeight::Number(*n),
        Tok::Pct(p) if *p < 0.0 => return Err(negative()),
        Tok::Pct(p) => LineHeight::Percent(*p),
        Tok::Dim(..) => {
            let l = value::length(t)?;
            if l.value < 0.0 {
                return Err(negative());
            }
            LineHeight::Length(l)
        }
        _ => {
            return Err(t.problem(
                "`line-height` takes `normal`, a number, a length or a percentage: `1.4`, `24px`",
            ));
        }
    })
}

/// `font-style`: `normal` or `italic`.
fn font_style(t: &T) -> Result<FontStyle, Problem> {
    if matches!(&t.tok, Tok::Ident(i) if i.starts_with("oblique")) {
        return Err(t
            .problem("`oblique` isn't supported yet")
            .help("write `italic`: a font without an italic face is slanted by the platform"));
    }
    kw!(t, "font-style", FontStyle)
}

/// `font-family`: families separated by commas, each a string, a generic family or a name of
/// unquoted words; the first the platform has is used.
fn font_families(ts: &[T]) -> Result<Vec<FontFamilyName>, Problem> {
    let mut out = Vec::new();
    for part in ts.split(|t| t.tok == Tok::Comma) {
        let Some(first) = part.first() else {
            return Err(whole_msg(ts, "a family is missing between the commas"));
        };
        let family = match part {
            [
                T {
                    tok: Tok::Str(s), ..
                },
            ] if !s.trim().is_empty() => FontFamilyName::Named(s.trim().to_owned()),
            _ if part.iter().all(|t| t.ident().is_some()) => {
                let name = part
                    .iter()
                    .filter_map(T::ident)
                    .collect::<Vec<_>>()
                    .join(" ");
                match (
                    css_schema::FontGeneric::from_name(&name.to_ascii_lowercase()),
                    name.as_str(),
                ) {
                    (Some(g), _) => FontFamilyName::Generic(g),
                    (None, "cursive" | "fantasy" | "math" | "emoji" | "fangsong") => {
                        return Err(first
                            .problem(format!("the generic family `{name}` isn't supported yet"))
                            .help("iOS and Android have no font of that kind: name a font, or use `serif`, `sans-serif`, `monospace`, `system-ui`, `ui-rounded`"));
                    }
                    (None, "inherit" | "initial" | "unset" | "revert") => {
                        return Err(first
                            .problem(format!("`{name}` isn't supported yet"))
                            .help("leave the declaration out to inherit; `system-ui` is the platform's font"));
                    }
                    (None, _) => FontFamilyName::Named(name),
                }
            }
            _ => {
                return Err(first
                    .problem("a family is a quoted name or a generic family")
                    .help("write `font-family: \"Inter\", system-ui;`"));
            }
        };
        out.push(family);
    }
    if out.len() > Limits::MAX_FAMILIES {
        return Err(whole_msg(
            ts,
            format!(
                "`font-family` takes at most {} families",
                Limits::MAX_FAMILIES
            ),
        ));
    }
    Ok(out)
}

/// `box-shadow`: `none`, or shadows separated by commas, each `inset? <x> <y> <blur>?
/// <spread>? <color>?` with `inset` and the color before or after the lengths.
/// `box-shadow`: plain lengths stay [`BoxShadow`]s; with an expression among
/// them the declaration is [`Style::Shadows`].
fn box_shadow(ts: &[T]) -> Result<Style, Problem> {
    let list = shadows(ts, false)?;
    let plain = |c: &css_schema::Calc| match c {
        css_schema::Calc::Length(l) => Some(*l),
        _ => None,
    };
    let boxes: Option<Vec<BoxShadow>> = list
        .iter()
        .map(|s| {
            Some(BoxShadow {
                x: plain(&s.x)?,
                y: plain(&s.y)?,
                blur: plain(&s.blur)?,
                spread: plain(&s.spread)?,
                color: s.color.clone(),
                inset: s.inset,
            })
        })
        .collect();
    Ok(match boxes {
        Some(b) => Style::BoxShadow(b),
        None => Style::Shadows(StyleProp::BoxShadow, list),
    })
}

/// The shadows of `box-shadow` or `text-shadow` (`text`: no spread, no `inset`), up to the
/// wire's bound of a list.
fn shadows(ts: &[T], text: bool) -> Result<Vec<css_schema::ShadowDecl>, Problem> {
    use css_schema::Calc;
    let (what, help) = if text {
        (
            "text-shadow",
            "a text shadow is `<offset-x> <offset-y> <blur>? <color>?`: `0 1px 2px rgb(0 0 0 / 0.3)`",
        )
    } else {
        (
            "box-shadow",
            "a shadow is `<offset-x> <offset-y> <blur>? <spread>? <color>?`, with `inset` first or last: `0 2px 8px rgb(0 0 0 / 0.2)`",
        )
    };
    if let [t] = ts
        && t.ident() == Some("none")
    {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    for part in ts.split(|t| t.tok == Tok::Comma) {
        let Some(first) = part.first() else {
            return Err(whole_msg(ts, "a shadow is missing between the commas").help(help));
        };
        let (mut inset, mut color, mut lengths) = (false, None, Vec::<(Calc, &T)>::new());
        // Lengths stand together: once another value follows them, none may come again.
        let mut closed = false;
        for t in part {
            let expr = matches!(&t.tok, Tok::Func(name, _) if value::is_calc(name));
            if matches!(t.tok, Tok::Dim(..) | Tok::Number(_)) || expr {
                if closed {
                    return Err(t
                        .problem("the lengths of a shadow stand together")
                        .help(help));
                }
                let c = if expr {
                    let c = value::calc(t)?;
                    if c.has_percent() {
                        return Err(t.problem("a shadow's lengths are lengths, not percentages"));
                    }
                    c
                } else {
                    Calc::Length(value::length(t)?)
                };
                lengths.push((c, t));
                continue;
            }
            closed |= !lengths.is_empty();
            if t.ident() == Some("inset") {
                if text {
                    return Err(t.problem("a text shadow has no `inset`"));
                }
                if std::mem::replace(&mut inset, true) {
                    return Err(t.problem("a shadow takes `inset` once"));
                }
            } else if matches!(t.tok, Tok::Pct(_)) {
                return Err(t.problem("a shadow's lengths are lengths, not percentages"));
            } else {
                let c = value::color(t).map_err(|p| p.help(help))?;
                if color.replace(c).is_some() {
                    return Err(t.problem("a shadow takes one color"));
                }
            }
        }
        let zero = || Calc::Length(Length::px(0.0));
        let mut it = lengths.iter().map(|(c, _)| c.clone());
        let (x, y, blur, spread) = match (lengths.len(), text) {
            (2, _) | (3, _) | (4, false) => (
                it.next().unwrap_or_else(zero),
                it.next().unwrap_or_else(zero),
                it.next().unwrap_or_else(zero),
                it.next().unwrap_or_else(zero),
            ),
            (4, true) => {
                return Err(lengths[3]
                    .1
                    .problem("a text shadow has no spread")
                    .help(help));
            }
            _ => {
                return Err(first
                    .problem(if text {
                        "a text shadow takes two or three lengths: the offsets, a blur"
                    } else {
                        "a shadow takes two to four lengths: the offsets, a blur, a spread"
                    })
                    .help(help));
            }
        };
        if let Calc::Length(l) = &blur
            && l.value < 0.0
        {
            return Err(lengths[2].1.problem("a blur can't be negative"));
        }
        out.push(css_schema::ShadowDecl {
            x,
            y,
            blur,
            spread,
            color: color.unwrap_or(Color::Current),
            inset,
        });
    }
    if out.len() > Limits::MAX_SHADOWS {
        return Err(whole_msg(
            ts,
            format!("`{what}` takes at most {} shadows", Limits::MAX_SHADOWS),
        )
        .help("the wire's bound of a list"));
    }
    Ok(out)
}

/// One word of `text-decoration-line`; `None` for `none`.
fn decoration_line(t: &T) -> Result<Option<u16>, Problem> {
    let name = t.ident().unwrap_or("");
    if name == "none" {
        return Ok(None);
    }
    if let Some((bit, _)) = TextDecorationLine::ALL.iter().find(|(_, n)| *n == name) {
        return Ok(Some(*bit));
    }
    Err(match name {
        "blink" => t.problem("`blink` is not a line a platform draws"),
        _ => t
            .problem(format!("`{name}` is not a line of `text-decoration`"))
            .maybe_help(did_you_mean(
                name,
                ["none", "underline", "overline", "line-through"],
            )),
    })
}

/// `text-decoration-line`: `none`, or one or both of `underline` and `line-through`.
fn decoration_lines(ts: &[T]) -> Result<u16, Problem> {
    let mut bits = 0u16;
    for t in ts {
        match decoration_line(t)? {
            Some(bit) => bits |= bit,
            None if ts.len() > 1 => {
                return Err(t.problem("`none` stands alone in `text-decoration-line`"));
            }
            None => {}
        }
    }
    Ok(bits)
}

/// `text-decoration-style` (`wavy` included).
fn decoration_style(t: &T) -> Result<TextDecorationStyle, Problem> {
    keyword(
        t,
        "text-decoration-style",
        TextDecorationStyle::from_name,
        ["solid", "double", "dotted", "dashed", "wavy"].into_iter(),
    )
}

fn non_negative(t: &T, prop: &str) -> Result<f32, Problem> {
    let n = value::number(t)?;
    if n < 0.0 {
        return Err(t.problem(format!("`{prop}` can't be negative")));
    }
    Ok(n)
}

/// Splits at top-level commas.
fn commas(ts: &[T]) -> Vec<&[T]> {
    ts.split(|t| t.tok == Tok::Comma).collect()
}

/// A transition target: `all` or a property, a shorthand naming its longhands.
fn targets(t: &T) -> Result<Vec<TransitionTarget>, Problem> {
    let Some(name) = t.ident() else {
        return Err(t.problem("expected a property name"));
    };
    if name == "all" {
        return Ok(vec![TransitionTarget::All]);
    }
    // A name this engine doesn't know (`fill`, `stroke`, `content-visibility`) is allowed in
    // the list and transitions nothing, as in CSS.
    let Ok(prop) = lookup(name) else {
        return Ok(Vec::new());
    };
    match prop {
        Prop::Long(p) => Ok(vec![TransitionTarget::Prop(p)]),
        Prop::Short(s) => Ok(longhands_of(Prop::Short(s))
            .as_slice()
            .iter()
            .copied()
            .map(TransitionTarget::Prop)
            .collect()),
    }
}

/// Stack-allocated longhand slice returned by [`longhands_of`], avoiding a `Vec` allocation.
#[derive(Clone, Copy)]
pub(crate) enum Longhands {
    One([StyleProp; 1]),
    Many(&'static [StyleProp]),
}

impl Longhands {
    pub(crate) fn as_slice(&self) -> &[StyleProp] {
        match self {
            Self::One(one) => one,
            Self::Many(many) => many,
        }
    }
}

/// The longhands a property sets: itself for a longhand, the longhands of a shorthand — what a
/// declaration whose value reads a custom property stands for before its value is known
/// . `font` without a family keeps the inherited one.
pub(crate) fn longhands_of(prop: Prop) -> Longhands {
    use StyleProp as P;
    let name = match prop {
        Prop::Long(p) => return Longhands::One([p]),
        Prop::Short(s) => s,
    };
    let slice: &'static [StyleProp] = match name {
        "padding" => &[
            P::PaddingTop,
            P::PaddingRight,
            P::PaddingBottom,
            P::PaddingLeft,
        ],
        "margin" => &[P::MarginTop, P::MarginRight, P::MarginBottom, P::MarginLeft],
        "inset" => &[P::Top, P::Right, P::Bottom, P::Left],
        "gap" => &[P::RowGap, P::ColumnGap],
        "container" => &[P::ContainerName, P::ContainerType],
        "overflow" => &[P::OverflowX, P::OverflowY],
        "overscroll-behavior" => &[P::OverscrollBehaviorX, P::OverscrollBehaviorY],
        "scroll-padding" => &[
            P::ScrollPaddingTop,
            P::ScrollPaddingRight,
            P::ScrollPaddingBottom,
            P::ScrollPaddingLeft,
        ],
        "scroll-padding-inline" => &[P::ScrollPaddingLeft, P::ScrollPaddingRight],
        "scroll-padding-block" => &[P::ScrollPaddingTop, P::ScrollPaddingBottom],
        "scroll-margin" => &[
            P::ScrollMarginTop,
            P::ScrollMarginRight,
            P::ScrollMarginBottom,
            P::ScrollMarginLeft,
        ],
        "scroll-margin-inline" => &[P::ScrollMarginLeft, P::ScrollMarginRight],
        "scroll-margin-block" => &[P::ScrollMarginTop, P::ScrollMarginBottom],
        "grid-row" => &[P::GridRowStart, P::GridRowEnd],
        "grid-column" => &[P::GridColumnStart, P::GridColumnEnd],
        "grid-area" => &[
            P::GridRowStart,
            P::GridColumnStart,
            P::GridRowEnd,
            P::GridColumnEnd,
        ],
        "grid-template" => &[
            P::GridTemplateRows,
            P::GridTemplateColumns,
            P::GridTemplateAreas,
        ],
        "grid" => &[
            P::GridTemplateRows,
            P::GridTemplateColumns,
            P::GridTemplateAreas,
            P::GridAutoRows,
            P::GridAutoColumns,
            P::GridAutoFlow,
        ],
        "place-items" => &[P::AlignItems, P::JustifyItems],
        "place-self" => &[P::AlignSelf, P::JustifySelf],
        "place-content" => &[P::AlignContent, P::JustifyContent],
        "padding-inline" => &[P::PaddingLeft, P::PaddingRight],
        "padding-block" => &[P::PaddingTop, P::PaddingBottom],
        "margin-inline" => &[P::MarginLeft, P::MarginRight],
        "margin-block" => &[P::MarginTop, P::MarginBottom],
        "inset-inline" => &[P::Left, P::Right],
        "inset-block" => &[P::Top, P::Bottom],
        "border-inline-color" => &[P::BorderLeftColor, P::BorderRightColor],
        "border-block-color" => &[P::BorderTopColor, P::BorderBottomColor],
        "border-inline-width" => &[P::BorderLeftWidth, P::BorderRightWidth],
        "border-block-width" => &[P::BorderTopWidth, P::BorderBottomWidth],
        "border-inline-style" => &[P::BorderLeftStyle, P::BorderRightStyle],
        "border-block-style" => &[P::BorderTopStyle, P::BorderBottomStyle],
        "border-inline-start" => &[P::BorderLeftWidth, P::BorderLeftStyle, P::BorderLeftColor],
        "border-inline-end" => &[P::BorderRightWidth, P::BorderRightStyle, P::BorderRightColor],
        "border-block-start" => &[P::BorderTopWidth, P::BorderTopStyle, P::BorderTopColor],
        "border-block-end" => &[P::BorderBottomWidth, P::BorderBottomStyle, P::BorderBottomColor],
        "border-inline" => &[
            P::BorderLeftWidth,
            P::BorderLeftStyle,
            P::BorderLeftColor,
            P::BorderRightWidth,
            P::BorderRightStyle,
            P::BorderRightColor,
        ],
        "border-block" => &[
            P::BorderTopWidth,
            P::BorderTopStyle,
            P::BorderTopColor,
            P::BorderBottomWidth,
            P::BorderBottomStyle,
            P::BorderBottomColor,
        ],
        "padding-inline-start" => &[P::PaddingLeft],
        "padding-inline-end" => &[P::PaddingRight],
        "padding-block-start" => &[P::PaddingTop],
        "padding-block-end" => &[P::PaddingBottom],
        "margin-inline-start" => &[P::MarginLeft],
        "margin-inline-end" => &[P::MarginRight],
        "margin-block-start" => &[P::MarginTop],
        "margin-block-end" => &[P::MarginBottom],
        "flex" => &[P::FlexGrow, P::FlexShrink, P::FlexBasis],
        "font" => &[
            P::FontSize,
            P::FontWeight,
            P::FontStyle,
            P::LineHeight,
            P::FontFamily,
            P::FontVariantCaps,
            P::FontVariantNumeric,
            P::FontVariantLigatures,
            P::FontVariantPosition,
            P::FontWidth,
            P::FontKerning,
            P::FontOpticalSizing,
        ],
        "font-variant" => &[
            P::FontVariantLigatures,
            P::FontVariantCaps,
            P::FontVariantNumeric,
            P::FontVariantPosition,
        ],
        "text-decoration" => &[
            P::TextDecorationLine,
            P::TextDecorationStyle,
            P::TextDecorationColor,
            P::TextDecorationThickness,
        ],
        "white-space" => &[P::WhiteSpaceCollapse, P::TextWrapMode],
        "text-wrap" => &[P::TextWrapMode, P::TextWrapStyle],
        "word-wrap" => &[P::OverflowWrap],
        "border" => &[
            P::BorderTopWidth,
            P::BorderRightWidth,
            P::BorderBottomWidth,
            P::BorderLeftWidth,
            P::BorderTopStyle,
            P::BorderRightStyle,
            P::BorderBottomStyle,
            P::BorderLeftStyle,
            P::BorderTopColor,
            P::BorderRightColor,
            P::BorderBottomColor,
            P::BorderLeftColor,
        ],
        "border-top" => &[P::BorderTopWidth, P::BorderTopStyle, P::BorderTopColor],
        "border-right" => &[
            P::BorderRightWidth,
            P::BorderRightStyle,
            P::BorderRightColor,
        ],
        "border-bottom" => &[
            P::BorderBottomWidth,
            P::BorderBottomStyle,
            P::BorderBottomColor,
        ],
        "border-left" => &[P::BorderLeftWidth, P::BorderLeftStyle, P::BorderLeftColor],
        "border-style" => &[
            P::BorderTopStyle,
            P::BorderRightStyle,
            P::BorderBottomStyle,
            P::BorderLeftStyle,
        ],
        "outline" => &[P::OutlineWidth, P::OutlineStyle, P::OutlineColor],
        "border-width" => &[
            P::BorderTopWidth,
            P::BorderRightWidth,
            P::BorderBottomWidth,
            P::BorderLeftWidth,
        ],
        "border-color" => &[
            P::BorderTopColor,
            P::BorderRightColor,
            P::BorderBottomColor,
            P::BorderLeftColor,
        ],
        "border-radius" => &[
            P::BorderTopLeftRadius,
            P::BorderTopRightRadius,
            P::BorderBottomRightRadius,
            P::BorderBottomLeftRadius,
        ],
        "background" => &[
            P::BackgroundColor,
            P::BackgroundImage,
            P::BackgroundPositionX,
            P::BackgroundPositionY,
            P::BackgroundSize,
            P::BackgroundRepeat,
            P::BackgroundAttachment,
            P::BackgroundOrigin,
            P::BackgroundClip,
        ],
        "background-position" => &[P::BackgroundPositionX, P::BackgroundPositionY],
        "mask" => &[
            P::MaskImage,
            P::MaskMode,
            P::MaskRepeat,
            P::MaskPosition,
            P::MaskClip,
            P::MaskOrigin,
            P::MaskSize,
            P::MaskComposite,
        ],
        "transition" => &[
            P::TransitionProperty,
            P::TransitionDuration,
            P::TransitionTimingFunction,
            P::TransitionDelay,
            P::TransitionBehavior,
        ],
        "animation" => &crate::grammar::animation::ANIMATION,
        "animation-range" => &[P::AnimationRangeStart, P::AnimationRangeEnd],
        "scroll-timeline" => &[P::ScrollTimelineName, P::ScrollTimelineAxis],
        "view-timeline" => &[
            P::ViewTimelineName,
            P::ViewTimelineAxis,
            P::ViewTimelineInset,
        ],
        _ => &[],
    };
    Longhands::Many(slice)
}

/// The longhands of one declaration.
pub(crate) fn declaration(prop: Prop, ts: &[T]) -> Result<Vec<Style>, Problem> {
    if ts.is_empty() {
        let name = match prop {
            Prop::Long(p) => p.name().unwrap_or("?"),
            Prop::Short(s) => s,
        };
        return Err(Problem::new(0, 1, format!("`{name}` needs a value")));
    }
    match prop {
        Prop::Long(p) => longhand(p, ts),
        Prop::Short(s) => shorthand(s, ts),
    }
}

fn longhand(p: StyleProp, ts: &[T]) -> Result<Vec<Style>, Problem> {
    use StyleProp as P;
    let name = p.name().unwrap_or("?");
    let one = || single(ts, name);
    let s = match p {
        // `-webkit-box` is the legacy display of a clamped block of lines (`display:
        // -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 2`): a block here.
        P::Display
            if one()?
                .ident()
                .is_some_and(|i| i.eq_ignore_ascii_case("-webkit-box")) =>
        {
            Style::Display(css_schema::Display::Block)
        }
        P::Display => Style::Display(kw!(one()?, name, Display)?),
        P::Position => Style::Position(kw!(one()?, name, Position)?),
        P::BoxSizing => Style::BoxSizing(kw!(one()?, name, BoxSizing)?),
        P::FlexDirection => Style::FlexDirection(kw!(one()?, name, FlexDirection)?),
        P::FlexWrap => Style::FlexWrap(kw!(one()?, name, FlexWrap)?),
        P::JustifyContent => Style::JustifyContent(kw!(one()?, name, AlignContent)?),
        P::AlignContent => Style::AlignContent(kw!(one()?, name, AlignContent)?),
        P::AlignItems => Style::AlignItems(kw!(one()?, name, AlignItems)?),
        P::AlignSelf => Style::AlignSelf(kw!(one()?, name, AlignSelf)?),

        P::GridAutoFlow => {
            let words: Vec<&str> = ts.iter().filter_map(T::ident).collect();
            let text = words.join(" ");
            Style::GridAutoFlow(GridAutoFlow::from_name(&text).ok_or_else(|| {
                whole_msg(ts, format!("`{text}` is not a value of `grid-auto-flow`"))
            })?)
        }
        P::FlexGrow => Style::FlexGrow(non_negative(one()?, name)?),
        P::FlexShrink => Style::FlexShrink(non_negative(one()?, name)?),
        P::AspectRatio => match ts {
            [a] => Style::AspectRatio(value::number(a)?),
            [a, s, b] if s.tok == Tok::Slash => {
                let (a, b) = (value::number(a)?, value::number(b)?);
                if b == 0.0 {
                    return Err(ts[2].problem("division by 0"));
                }
                Style::AspectRatio(a / b)
            }
            _ => return Err(whole_msg(ts, "`aspect-ratio` takes a number or `w / h`")),
        },
        P::FlexBasis => size(p, one()?, Style::FlexBasis)?,
        P::RowGap => lp(p, one()?, Style::RowGap)?,
        P::ColumnGap => lp(p, one()?, Style::ColumnGap)?,
        P::Width => size(p, one()?, Style::Width)?,
        P::Height => size(p, one()?, Style::Height)?,
        P::MinWidth => size(p, one()?, Style::MinWidth)?,
        P::MinHeight => size(p, one()?, Style::MinHeight)?,
        P::MaxWidth => size(p, one()?, Style::MaxWidth)?,
        P::MaxHeight => size(p, one()?, Style::MaxHeight)?,
        P::PaddingTop => lp(p, one()?, Style::PaddingTop)?,
        P::PaddingRight => lp(p, one()?, Style::PaddingRight)?,
        P::PaddingBottom => lp(p, one()?, Style::PaddingBottom)?,
        P::PaddingLeft => lp(p, one()?, Style::PaddingLeft)?,
        P::MarginTop => dim(p, one()?, Style::MarginTop)?,
        P::MarginRight => dim(p, one()?, Style::MarginRight)?,
        P::MarginBottom => dim(p, one()?, Style::MarginBottom)?,
        P::MarginLeft => dim(p, one()?, Style::MarginLeft)?,
        P::Top => dim(p, one()?, Style::Top)?,
        P::Right => dim(p, one()?, Style::Right)?,
        P::Bottom => dim(p, one()?, Style::Bottom)?,
        P::Left => dim(p, one()?, Style::Left)?,
        P::GridTemplateColumns => Style::GridTemplateColumns(grid::template(ts)?),
        P::GridTemplateRows => Style::GridTemplateRows(grid::template(ts)?),
        P::GridColumnStart => Style::GridColumnStart(grid::line(ts)?),
        P::GridRowStart => Style::GridRowStart(grid::line(ts)?),
        P::GridColumnEnd => Style::GridColumnEnd(grid::line(ts)?),
        P::GridRowEnd => Style::GridRowEnd(grid::line(ts)?),
        P::GridTemplateAreas => Style::GridTemplateAreas(grid::areas(ts)?),
        P::GridAutoRows => Style::GridAutoRows(grid::auto_tracks(ts)?),
        P::GridAutoColumns => Style::GridAutoColumns(grid::auto_tracks(ts)?),
        P::JustifyItems => Style::JustifyItems(grid::justify_items(one()?, true)?),
        P::JustifySelf => Style::JustifySelf(grid::justify_items(one()?, false)?),
        P::Order => grid::order(one()?)?,
        P::Color => Style::Color(value::color(one()?)?),
        P::BackgroundColor => Style::BackgroundColor(value::color(one()?)?),
        P::BackgroundImage
        | P::BackgroundSize
        | P::BackgroundPositionX
        | P::BackgroundPositionY
        | P::BackgroundRepeat
        | P::BackgroundOrigin
        | P::BackgroundClip
        | P::BackgroundBlendMode
        | P::BackgroundAttachment => background::longhand(p, ts)?,
        P::BorderTopColor => Style::BorderTopColor(value::color(one()?)?),
        P::BorderRightColor => Style::BorderRightColor(value::color(one()?)?),
        P::BorderBottomColor => Style::BorderBottomColor(value::color(one()?)?),
        P::BorderLeftColor => Style::BorderLeftColor(value::color(one()?)?),
        P::AccentColor => {
            let t = one()?;
            if t.ident() == Some("auto") {
                // The platform's accent, which a later rule's `auto` puts back over an
                // inherited one.
                Style::AccentColor(css_schema::Color::Role(css_schema::ColorRole::Accent))
            } else {
                Style::AccentColor(value::color(t)?)
            }
        }
        P::Opacity => {
            let t = one()?;
            let v = match t.tok {
                Tok::Number(n) => n,
                Tok::Pct(p) => p / 100.0,
                _ => return Err(t.problem("`opacity` takes a number from 0 to 1 or a percentage")),
            };
            Style::Opacity(v.clamp(0.0, 1.0))
        }
        P::BorderTopStyle => Style::BorderTopStyle(line_style(one()?, false)?),
        P::BorderRightStyle => Style::BorderRightStyle(line_style(one()?, false)?),
        P::BorderBottomStyle => Style::BorderBottomStyle(line_style(one()?, false)?),
        P::BorderLeftStyle => Style::BorderLeftStyle(line_style(one()?, false)?),
        P::OutlineWidth => Style::OutlineWidth(border_width(one()?)?),
        P::OutlineStyle => Style::OutlineStyle(line_style(one()?, true)?),
        P::OutlineColor => {
            let t = one()?;
            Style::OutlineColor(match t.ident() {
                Some("auto") => None,
                _ => Some(value::color(t)?),
            })
        }
        P::OutlineOffset => Style::OutlineOffset(
            value::length(one()?)
                .map_err(|p| p.help("`outline-offset` takes a length: `2px`, `-1px`"))?,
        ),
        P::BorderTopWidth => Style::BorderTopWidth(border_width(one()?)?),
        P::BorderRightWidth => Style::BorderRightWidth(border_width(one()?)?),
        P::BorderBottomWidth => Style::BorderBottomWidth(border_width(one()?)?),
        P::BorderLeftWidth => Style::BorderLeftWidth(border_width(one()?)?),
        // One radius, or the horizontal and the vertical one: `40px 20px`, `50%`.
        _ if p.is_radius() => match ts {
            [h] => corner(p, radius(h)?, None),
            [h, v] => corner(p, radius(h)?, Some(radius(v)?)),
            _ => {
                return Err(whole_msg(
                    ts,
                    format!("`{name}` takes one radius, or a horizontal and a vertical one"),
                ));
            }
        },
        P::CornerShape => match ts {
            [t] => Style::CornerShape(kw!(t, name, CornerShape)?),
            _ => {
                return Err(whole_msg(
                    ts,
                    "`corner-shape` takes one shape for all four corners yet",
                ));
            }
        },
        P::FontSize => font_size(one()?)?,
        P::FontWeight => Style::FontWeight(value::font_weight(one()?)?),
        P::TextAlign => Style::TextAlign(kw!(one()?, name, TextAlign)?),
        P::LineClamp => {
            let t = one()?;
            match t.tok {
                _ if t.ident() == Some("none") => Style::LineClamp(0),
                Tok::Number(n) if n.fract() == 0.0 && n >= 1.0 => Style::LineClamp(n as u32),
                _ => return Err(t.problem("`line-clamp` takes `none` or a positive integer")),
            }
        }
        P::Appearance => {
            let t = one()?;
            // CSS Form Control Styling's base appearance: the mode a control the author draws is in
            // here is `none`.
            if matches!(t.ident(), Some("base" | "base-select")) {
                return Err(t
                    .problem("`appearance: base` is `appearance: none` in nucss")
                    .help("with `none` the author draws the control and its parts (`::slider-thumb`, …)"));
            }
            Style::Appearance(kw!(t, name, Appearance)?)
        }
        P::ColorScheme => Style::ColorScheme(color_scheme(ts)?),
        P::ContainerType => Style::ContainerType(container_type(ts)?),
        P::ContainerName => Style::ContainerName(container_names(ts)?),
        P::LineHeight => line_height_style(one()?)?,
        P::LetterSpacing => {
            let t = one()?;
            if let Some(c) = value::text_calc(t, name, false) {
                return Ok(vec![Style::Calc(p, c?)]);
            }
            Style::LetterSpacing(match t.ident() {
                Some("normal") => None,
                _ => Some(value::length(t).map_err(|p| {
                    p.help("`letter-spacing` takes `normal` or a length: `0.5px`, `0.02em`")
                })?),
            })
        }
        P::FontStyle => Style::FontStyle(font_style(one()?)?),
        P::FontFamily => Style::FontFamily(font_families(ts)?),
        P::BoxShadow => box_shadow(ts)?,
        P::TextShadow => Style::Shadows(P::TextShadow, shadows(ts, true)?),
        P::ClipPath => Style::ClipPath(crate::grammar::shape::clip_path(ts)?),
        P::TextDecorationLine => Style::TextDecorationLine(decoration_lines(ts)?),
        P::TextDecorationColor => Style::TextDecorationColor(value::color(one()?)?),
        P::TextDecorationStyle => Style::TextDecorationStyle(decoration_style(one()?)?),
        P::OverflowWrap => Style::OverflowWrap(kw!(one()?, name, OverflowWrap)?),
        P::OverflowX
        | P::OverflowY
        | P::Visibility
        | P::PointerEvents
        | P::Cursor
        | P::OverscrollBehaviorX
        | P::OverscrollBehaviorY
        | P::ScrollSnapType
        | P::ScrollSnapAlign
        | P::ScrollSnapStop
        | P::ScrollPaddingTop
        | P::ScrollPaddingRight
        | P::ScrollPaddingBottom
        | P::ScrollPaddingLeft
        | P::ScrollMarginTop
        | P::ScrollMarginRight
        | P::ScrollMarginBottom
        | P::ScrollMarginLeft => behaviour::longhand(p, ts)?,
        P::WhiteSpaceCollapse
        | P::TextWrapMode
        | P::TextWrapStyle
        | P::TextOverflow
        | P::TextIndent
        | P::TextUnderlineOffset
        | P::TextDecorationThickness
        | P::TextUnderlinePosition
        | P::TabSize
        | P::WordSpacing
        | P::VerticalAlign
        | P::UserSelect => text::longhand(p, ts)?,
        P::Filter
        | P::BackdropFilter
        | P::MixBlendMode
        | P::Isolation
        | P::MaskImage
        | P::MaskMode
        | P::MaskRepeat
        | P::MaskPosition
        | P::MaskClip
        | P::MaskOrigin
        | P::MaskSize
        | P::MaskComposite => crate::grammar::effects::longhand(p, ts)?,
        P::FontVariantNumeric
        | P::FontVariantCaps
        | P::FontVariantLigatures
        | P::FontVariantPosition
        | P::FontFeatureSettings
        | P::FontVariationSettings
        | P::FontWidth
        | P::FontOpticalSizing
        | P::FontKerning => crate::grammar::font::longhand(p, ts)?,
        P::ObjectFit => {
            let t = one()?;
            let w = t.ident().unwrap_or("");
            Style::ObjectFit(css_schema::ObjectFit::from_name(w).ok_or_else(|| {
                t.problem(format!("`{w}` is not a value of `object-fit`"))
                    .maybe_help(did_you_mean(
                        w,
                        ["fill", "contain", "cover", "none", "scale-down"],
                    ))
            })?)
        }
        P::ObjectPosition => {
            let at = background::position(ts)
                .map_err(|p| p.help("`object-position: center`, `left 25%`, `10px 0`"))?;
            // Only the host knows the room the picture leaves: an offset from the far edge is a
            // percentage (`Lengths`).
            for a in [at.x, at.y] {
                if a.from_end && !matches!(a.offset, LengthPercentage::Percent(_)) {
                    return Err(whole_msg(
                        ts,
                        "an offset from the right or the bottom of an image isn't supported yet",
                    )
                    .help("give it from the left and the top, or as a percentage"));
                }
            }
            Style::ObjectPosition(at)
        }
        P::WordBreak => {
            let t = one()?;
            if t.ident() == Some("break-word") {
                return Err(t
                    .problem("`word-break: break-word` is deprecated in CSS")
                    .help("write `overflow-wrap: anywhere`"));
            }
            Style::WordBreak(kw!(t, name, WordBreak)?)
        }
        P::Hyphens => Style::Hyphens(kw!(one()?, name, Hyphens)?),
        P::TextTransform => Style::TextTransform(kw!(one()?, name, TextTransform)?),
        P::ZIndex => {
            let t = one()?;
            match value::integer(t) {
                _ if t.ident() == Some("auto") => Style::ZIndex(None),
                Some(n) => Style::ZIndex(Some(n)),
                None => return Err(t.problem("`z-index` takes `auto` or an integer")),
            }
        }
        P::Transform
        | P::Translate
        | P::Rotate
        | P::Scale
        | P::TransformOrigin
        | P::TransformBox
        | P::Perspective
        | P::PerspectiveOrigin
        | P::BackfaceVisibility
        | P::TransformStyle => transform::longhand(p, ts)?,
        P::TransitionProperty => {
            if ts.len() == 1 && ts[0].ident() == Some("none") {
                Style::TransitionProperty(Vec::new())
            } else {
                let mut all = Vec::new();
                for part in commas(ts) {
                    all.extend(targets(single(part, name)?)?);
                }
                Style::TransitionProperty(all)
            }
        }
        P::TransitionDuration | P::TransitionDelay => {
            let mut v = Vec::new();
            for part in commas(ts) {
                let t = value::time(single(part, name)?)?;
                if p == P::TransitionDuration && t < 0.0 {
                    return Err(part[0].problem("a duration can't be negative"));
                }
                v.push(t);
            }
            if p == P::TransitionDuration {
                Style::TransitionDuration(v)
            } else {
                Style::TransitionDelay(v)
            }
        }
        P::TransitionTimingFunction => Style::TransitionTimingFunction(
            commas(ts)
                .into_iter()
                .map(|part| value::easing(single(part, name)?))
                .collect::<Result<_, _>>()?,
        ),
        P::TransitionBehavior => {
            Style::TransitionBehavior(
                commas(ts)
                    .into_iter()
                    .map(|part| match single(part, name)?.ident() {
                        Some("normal") => Ok(false),
                        Some("allow-discrete") => Ok(true),
                        _ => Err(part[0]
                            .problem("`transition-behavior` is `normal` or `allow-discrete`")),
                    })
                    .collect::<Result<_, _>>()?,
            )
        }
        P::InterpolateSize => match one()?.ident() {
            Some("numeric-only") => Style::InterpolateSize(false),
            Some("allow-keywords") => Style::InterpolateSize(true),
            _ => {
                return Err(whole_msg(
                    ts,
                    "`interpolate-size` is `numeric-only` or `allow-keywords`",
                ));
            }
        },
        p if p.kind() == css_schema::StyleKind::Motion => {
            crate::grammar::animation::longhand(p, ts)?
        }
        P::Stack | P::Hit | P::Placeholder | P::Runs => {
            return Err(whole_msg(
                ts,
                format!("`{name}` is what the engine tells a painter, not a property"),
            ));
        }
        P::Unknown(_) | _ => return Err(whole_msg(ts, format!("`{name}` is not supported"))),
    };
    Ok(vec![s])
}

/// `font: [ <style> || <weight> ]? <size> [ / <line-height> ]?`, or a text style alone or after
/// a weight: `font: italic 600 1rem/1.4`, `font: var(--font-body)`, `font: 600
/// var(--font-body)`. Like CSS's shorthand it sets every font longhand: the ones it doesn't
/// name take their initial values (`font-style: normal`, `line-height: normal`, and the
/// weight 400 — or the text style's own).
fn font(ts: &[T]) -> Result<Vec<Style>, Problem> {
    const HELP: &str = "`font` takes an optional style and weight, a size or a text style, an optional line height and families: `font: italic 600 1rem/1.4 \"Inter\", sans-serif`, `font: 600 var(--font-body)`";
    let (before, after) = match ts.iter().position(|t| t.tok == Tok::Slash) {
        Some(i) => (&ts[..i], Some(&ts[i + 1..])),
        None => (ts, None),
    };
    // Without a `/`, the families follow the size: the size is the first token that isn't a
    // style or a weight.
    let (before, families_after_size) = match after {
        Some(_) => (before, &[][..]),
        None => {
            let is_lead = |t: &T| {
                let word = t.ident().unwrap_or("");
                matches!(
                    word,
                    "italic" | "normal" | "bold" | "bolder" | "lighter" | "small-caps"
                ) || word.starts_with("oblique")
                    || crate::grammar::font::width_keyword(word).is_some()
                    || matches!(t.tok, Tok::Number(_))
            };
            let size_at = before
                .iter()
                .position(|t| !is_lead(t))
                .unwrap_or(before.len());
            let end = (size_at + 1).min(before.len());
            (&before[..end], &before[end..])
        }
    };
    let Some((size, lead)) = before.split_last() else {
        return Err(whole_msg(ts, "`font` needs a size").help(HELP));
    };
    let size = font_size(size).map_err(|p| p.help(HELP))?;
    let (mut style, mut weight, mut caps, mut width) = (None, None, None, None);
    for t in lead {
        let word = t.ident().unwrap_or("");
        if word == "small-caps" {
            if caps
                .replace(css_schema::FontVariantCaps::SmallCaps)
                .is_some()
            {
                return Err(t.problem("`font` takes `small-caps` once").help(HELP));
            }
        } else if let Some(w) =
            crate::grammar::font::width_keyword(word).filter(|_| word != "normal")
        {
            if width.replace(w).is_some() {
                return Err(t.problem("`font` takes one width").help(HELP));
            }
        } else if word == "italic" || word.starts_with("oblique") {
            if style.replace(font_style(t)?).is_some() {
                return Err(t.problem("`font` takes one style").help(HELP));
            }
        } else if word == "normal" {
            // `normal` names whichever of the two isn't given: both initial values.
        } else if weight
            .replace(value::font_weight(t).map_err(|p| p.help(HELP))?)
            .is_some()
        {
            return Err(t.problem("`font` takes one weight").help(HELP));
        }
    }
    let (line, families) = match after {
        Some([]) => {
            return Err(whole_msg(ts, "`font` takes a line height after `/`").help(HELP));
        }
        Some([t, families @ ..]) => (line_height_style(t)?, families),
        None => (Style::LineHeight(LineHeight::Normal), &[][..]),
    };
    let families = if families.is_empty() {
        families_after_size
    } else {
        families
    };
    let weight = match (weight, &size) {
        (Some(w), _) => w,
        (None, Style::FontSize(FontSize::Role(r))) => FontWeight::Role(*r),
        (None, _) => FontWeight::Number(400.0),
    };
    let mut out = vec![
        size,
        Style::FontWeight(weight),
        Style::FontStyle(style.unwrap_or(FontStyle::Normal)),
        line,
        // The rest of the font's longhands, as CSS Fonts 4 resets them.
        Style::FontVariantCaps(caps.unwrap_or(css_schema::FontVariantCaps::Normal)),
        Style::FontVariantNumeric(0),
        Style::FontVariantLigatures(0),
        Style::FontVariantPosition(css_schema::FontVariantPosition::Normal),
        Style::FontWidth(width.unwrap_or(100.0)),
        Style::FontKerning(css_schema::FontKerning::Auto),
        Style::FontOpticalSizing(css_schema::FontOpticalSizing::Auto),
    ];
    // CSS's `font` needs a family; this one keeps the inherited family when none is given, so
    // `font: var(--font-body)` stays what it was.
    if !families.is_empty() {
        out.push(Style::FontFamily(font_families(families)?));
    }
    Ok(out)
}

/// 1–4 values to top, right, bottom, left.
fn sides<'a>(ts: &'a [T], what: &str) -> Result<[&'a T; 4], Problem> {
    match ts {
        [a] => Ok([a, a, a, a]),
        [a, b] => Ok([a, b, a, b]),
        [a, b, c] => Ok([a, b, c, b]),
        [a, b, c, d] => Ok([a, b, c, d]),
        _ => Err(whole_msg(ts, format!("`{what}` takes one to four values"))),
    }
}

fn each(props: [StyleProp; 4], values: [&T; 4]) -> Result<Vec<Style>, Problem> {
    let mut out = Vec::new();
    for (p, t) in props.into_iter().zip(values) {
        out.extend(longhand(p, std::slice::from_ref(t))?);
    }
    Ok(out)
}

/// `border-*` and `border`: `<width> || <style> || <color>`, any order. As CSS it sets
/// all three: a width it doesn't give is `medium`, a style `none`, a color `currentcolor`.
fn border_side(ts: &[T], width: StyleProp, color: StyleProp) -> Result<Vec<Style>, Problem> {
    const HELP: &str = "`border: 1px solid var(--separator)`: a width, a style and a color";
    let (mut w, mut st, mut c) = (None, None, None);
    for t in ts {
        let word = t.ident().unwrap_or("");
        if css_schema::LineStyle::from_name(word).is_some() {
            if st.replace(line_style(t, false)?).is_some() {
                return Err(t.problem("a border takes one style").help(HELP));
            }
        } else if let Ok(l) = border_width(t) {
            if w.replace(l).is_some() {
                return Err(t.problem("a border takes one width").help(HELP));
            }
        } else {
            let col = value::color(t)
                .map_err(|_| t.problem("expected a width, a style or a color").help(HELP))?;
            if c.replace(col).is_some() {
                return Err(t.problem("a border takes one color").help(HELP));
            }
        }
    }
    let w = w.unwrap_or(Length::px(3.0));
    let st = st.unwrap_or(css_schema::LineStyle::None);
    Ok(vec![
        match width {
            StyleProp::BorderTopWidth => Style::BorderTopWidth(w),
            StyleProp::BorderRightWidth => Style::BorderRightWidth(w),
            StyleProp::BorderBottomWidth => Style::BorderBottomWidth(w),
            _ => Style::BorderLeftWidth(w),
        },
        match width {
            StyleProp::BorderTopWidth => Style::BorderTopStyle(st),
            StyleProp::BorderRightWidth => Style::BorderRightStyle(st),
            StyleProp::BorderBottomWidth => Style::BorderBottomStyle(st),
            _ => Style::BorderLeftStyle(st),
        },
        color_of(color, c.unwrap_or(Color::Current)),
    ])
}

/// `outline: <width> || <style> || <color>`; as CSS it sets all three: `medium`,
/// `none`, `auto`.
fn outline(ts: &[T]) -> Result<Vec<Style>, Problem> {
    const HELP: &str = "`outline: 2px solid var(--accent)`, `outline: auto`";
    let (mut w, mut st, mut c) = (None, None, None);
    for t in ts {
        let word = t.ident().unwrap_or("");
        if css_schema::LineStyle::from_name(word).is_some() {
            if st.replace(line_style(t, true)?).is_some() {
                return Err(t.problem("an outline takes one style").help(HELP));
            }
        } else if let Ok(l) = border_width(t) {
            if w.replace(l).is_some() {
                return Err(t.problem("an outline takes one width").help(HELP));
            }
        } else {
            let col = value::color(t)
                .map_err(|_| t.problem("expected a width, a style or a color").help(HELP))?;
            if c.replace(col).is_some() {
                return Err(t.problem("an outline takes one color").help(HELP));
            }
        }
    }
    Ok(vec![
        Style::OutlineWidth(w.unwrap_or(Length::px(3.0))),
        Style::OutlineStyle(st.unwrap_or(css_schema::LineStyle::None)),
        Style::OutlineColor(c),
    ])
}

fn color_of(p: StyleProp, c: Color) -> Style {
    match p {
        StyleProp::BorderTopColor => Style::BorderTopColor(c),
        StyleProp::BorderRightColor => Style::BorderRightColor(c),
        StyleProp::BorderBottomColor => Style::BorderBottomColor(c),
        _ => Style::BorderLeftColor(c),
    }
}

fn shorthand(s: &str, ts: &[T]) -> Result<Vec<Style>, Problem> {
    use StyleProp as P;
    const PADDING: [P; 4] = [
        P::PaddingTop,
        P::PaddingRight,
        P::PaddingBottom,
        P::PaddingLeft,
    ];
    const MARGIN: [P; 4] = [P::MarginTop, P::MarginRight, P::MarginBottom, P::MarginLeft];
    const INSET: [P; 4] = [P::Top, P::Right, P::Bottom, P::Left];
    match s {
        "grid-row" => return grid::pair(ts, true),
        "grid-column" => return grid::pair(ts, false),
        "grid-area" => return grid::area(ts),
        "grid-template" => return grid::grid_template(ts),
        "grid" => return grid::grid(ts),
        "place-items" => return grid::place_items(ts, true),
        "place-self" => return grid::place_items(ts, false),
        "place-content" => return grid::place_content(ts),
        _ => {}
    }
    match s {
        "overflow" => return behaviour::overflow(ts),
        "overscroll-behavior" => return behaviour::overscroll(ts),
        _ => {}
    }
    if let Some(r) = behaviour::shorthand(s, ts) {
        return r;
    }
    let two = |props: [P; 2]| -> Result<Vec<Style>, Problem> {
        let (a, b) = match ts {
            [a] => (a, a),
            [a, b] => (a, b),
            _ => return Err(whole_msg(ts, format!("`{s}` takes one or two values"))),
        };
        let mut out = longhand(props[0], std::slice::from_ref(a))?;
        out.extend(longhand(props[1], std::slice::from_ref(b))?);
        Ok(out)
    };
    let one = |p: P| longhand(p, ts);
    match s {
        // `container: <name>+ [/ <type>]?` (CSS Containment 3).
        "container" => {
            let (names, ty) = match ts.iter().position(|t| t.tok == Tok::Slash) {
                Some(i) => (&ts[..i], Some(&ts[i + 1..])),
                None => (ts, None),
            };
            let mut out = vec![Style::ContainerName(container_names(names)?)];
            out.push(match ty {
                Some(t) => Style::ContainerType(container_type(t)?),
                None => Style::ContainerType(css_schema::ContainerType::Normal),
            });
            Ok(out)
        }
        "padding" => each(PADDING, sides(ts, s)?),
        "margin" => each(MARGIN, sides(ts, s)?),
        "inset" => each(INSET, sides(ts, s)?),
        "gap" => two([P::RowGap, P::ColumnGap]),
        "padding-inline" => two([P::PaddingLeft, P::PaddingRight]),
        "padding-block" => two([P::PaddingTop, P::PaddingBottom]),
        "margin-inline" => two([P::MarginLeft, P::MarginRight]),
        "margin-block" => two([P::MarginTop, P::MarginBottom]),
        "inset-inline" => two([P::Left, P::Right]),
        "inset-block" => two([P::Top, P::Bottom]),
        "border-inline-color" => two([P::BorderLeftColor, P::BorderRightColor]),
        "border-block-color" => two([P::BorderTopColor, P::BorderBottomColor]),
        "border-inline-width" => two([P::BorderLeftWidth, P::BorderRightWidth]),
        "border-block-width" => two([P::BorderTopWidth, P::BorderBottomWidth]),
        "border-inline-style" => two([P::BorderLeftStyle, P::BorderRightStyle]),
        "border-block-style" => two([P::BorderTopStyle, P::BorderBottomStyle]),
        "border-inline-start" => border_side(ts, P::BorderLeftWidth, P::BorderLeftColor),
        "border-inline-end" => border_side(ts, P::BorderRightWidth, P::BorderRightColor),
        "border-block-start" => border_side(ts, P::BorderTopWidth, P::BorderTopColor),
        "border-block-end" => border_side(ts, P::BorderBottomWidth, P::BorderBottomColor),
        // One value for both sides of the axis.
        "border-inline" => {
            let mut out = border_side(ts, P::BorderLeftWidth, P::BorderLeftColor)?;
            out.extend(border_side(ts, P::BorderRightWidth, P::BorderRightColor)?);
            Ok(out)
        }
        "border-block" => {
            let mut out = border_side(ts, P::BorderTopWidth, P::BorderTopColor)?;
            out.extend(border_side(ts, P::BorderBottomWidth, P::BorderBottomColor)?);
            Ok(out)
        }
        "padding-inline-start" => one(P::PaddingLeft),
        "padding-inline-end" => one(P::PaddingRight),
        "padding-block-start" => one(P::PaddingTop),
        "padding-block-end" => one(P::PaddingBottom),
        "margin-inline-start" => one(P::MarginLeft),
        "margin-inline-end" => one(P::MarginRight),
        "margin-block-start" => one(P::MarginTop),
        "margin-block-end" => one(P::MarginBottom),
        "flex" => {
            let basis = |t: &T| longhand(P::FlexBasis, std::slice::from_ref(t));
            match ts {
                [t] if t.ident() == Some("none") => Ok(vec![
                    Style::FlexGrow(0.0),
                    Style::FlexShrink(0.0),
                    Style::FlexBasis(Dimension::Auto),
                ]),
                [t] if t.ident() == Some("auto") => Ok(vec![
                    Style::FlexGrow(1.0),
                    Style::FlexShrink(1.0),
                    Style::FlexBasis(Dimension::Auto),
                ]),
                [t] if matches!(t.tok, Tok::Number(_)) => Ok(vec![
                    Style::FlexGrow(non_negative(t, s)?),
                    Style::FlexShrink(1.0),
                    Style::FlexBasis(Dimension::Percent(0.0)),
                ]),
                [t] => {
                    let mut out = vec![Style::FlexGrow(1.0), Style::FlexShrink(1.0)];
                    out.extend(basis(t)?);
                    Ok(out)
                }
                [g, k] if matches!(k.tok, Tok::Number(_)) => Ok(vec![
                    Style::FlexGrow(non_negative(g, s)?),
                    Style::FlexShrink(non_negative(k, s)?),
                    Style::FlexBasis(Dimension::Percent(0.0)),
                ]),
                [g, b] => {
                    let mut out =
                        vec![Style::FlexGrow(non_negative(g, s)?), Style::FlexShrink(1.0)];
                    out.extend(basis(b)?);
                    Ok(out)
                }
                [g, k, b] => {
                    let mut out = vec![
                        Style::FlexGrow(non_negative(g, s)?),
                        Style::FlexShrink(non_negative(k, s)?),
                    ];
                    out.extend(basis(b)?);
                    Ok(out)
                }
                _ => Err(whole_msg(
                    ts,
                    "`flex` takes a grow factor, a shrink factor and a basis",
                )),
            }
        }
        "font" => font(ts),
        "font-variant" => crate::grammar::font::variant(ts),
        // `text-decoration: <line> || <style> || <color>`, in any order (CSS). Like every
        // shorthand it sets the longhands it doesn't name to their initial values: no line,
        // `solid`, `currentcolor`.
        "text-decoration" => {
            let (mut lines, mut style, mut color, mut thick) = (None::<u16>, None, None, None);
            for t in ts {
                let word = t.ident().unwrap_or("");
                if matches!(word, "auto" | "from-font")
                    || matches!(&t.tok, Tok::Dim(..) | Tok::Pct(_))
                    || matches!(&t.tok, Tok::Func(f, _) if value::is_calc(f))
                {
                    if thick.replace(text::thickness(t)?).is_some() {
                        return Err(t.problem("`text-decoration` takes one thickness"));
                    }
                    continue;
                }
                if matches!(
                    word,
                    "none" | "underline" | "line-through" | "overline" | "blink"
                ) {
                    let bit = decoration_line(t)?.unwrap_or(0);
                    lines = Some(lines.unwrap_or(0) | bit);
                } else if matches!(word, "solid" | "double" | "dotted" | "dashed" | "wavy") {
                    if style.replace(decoration_style(t)?).is_some() {
                        return Err(t.problem("`text-decoration` takes one style"));
                    }
                } else {
                    let c = value::color(t).map_err(|p| {
                        p.help("`text-decoration` takes lines (`underline`, `overline`, `line-through`), a style (`solid`, `double`, `dotted`, `dashed`, `wavy`), a color and a thickness")
                    })?;
                    if color.replace(c).is_some() {
                        return Err(t.problem("`text-decoration` takes one color"));
                    }
                }
            }
            Ok(vec![
                Style::TextDecorationLine(lines.unwrap_or(0)),
                Style::TextDecorationStyle(style.unwrap_or(TextDecorationStyle::Solid)),
                Style::TextDecorationColor(color.unwrap_or(Color::Current)),
                thick.unwrap_or(Style::TextDecorationThickness(css_schema::Thickness::Auto)),
            ])
        }
        "white-space" => text::white_space(ts),
        "text-wrap" => text::text_wrap(ts),
        "word-wrap" => longhand(P::OverflowWrap, ts),
        "border" => {
            let mut out = Vec::new();
            for (w, c) in [
                (P::BorderTopWidth, P::BorderTopColor),
                (P::BorderRightWidth, P::BorderRightColor),
                (P::BorderBottomWidth, P::BorderBottomColor),
                (P::BorderLeftWidth, P::BorderLeftColor),
            ] {
                out.extend(border_side(ts, w, c)?);
            }
            Ok(out)
        }
        "border-top" => border_side(ts, P::BorderTopWidth, P::BorderTopColor),
        "border-right" => border_side(ts, P::BorderRightWidth, P::BorderRightColor),
        "border-bottom" => border_side(ts, P::BorderBottomWidth, P::BorderBottomColor),
        "border-left" => border_side(ts, P::BorderLeftWidth, P::BorderLeftColor),
        "border-width" => each(
            [
                P::BorderTopWidth,
                P::BorderRightWidth,
                P::BorderBottomWidth,
                P::BorderLeftWidth,
            ],
            sides(ts, s)?,
        ),
        "border-color" => each(
            [
                P::BorderTopColor,
                P::BorderRightColor,
                P::BorderBottomColor,
                P::BorderLeftColor,
            ],
            sides(ts, s)?,
        ),
        "border-radius" => {
            // `<h>{1,4} [ / <v>{1,4} ]`: horizontal radii, then vertical ones (CSS).
            let mut parts = ts.split(|t| t.tok == Tok::Slash);
            let (h, v) = (parts.next().unwrap_or(ts), parts.next());
            if parts.next().is_some() || h.is_empty() || v.is_some_and(<[T]>::is_empty) {
                return Err(whole_msg(
                    ts,
                    "`border-radius` takes one to four radii, then `/` and one to four vertical radii",
                ));
            }
            let h = sides(h, s)?;
            let v = v.map(|v| sides(v, s)).transpose()?;
            let mut out = Vec::new();
            for (i, p) in CORNERS.into_iter().enumerate() {
                let vertical = match &v {
                    Some(v) => Some(radius(v[i])?),
                    None => None,
                };
                out.push(corner(p, radius(h[i])?, vertical));
            }
            Ok(out)
        }
        "border-style" => each(
            [
                P::BorderTopStyle,
                P::BorderRightStyle,
                P::BorderBottomStyle,
                P::BorderLeftStyle,
            ],
            sides(ts, s)?,
        ),
        "outline" => outline(ts),
        "background" => background::shorthand(ts),
        "mask" => crate::grammar::effects::mask(ts),
        "background-position" => background::position_shorthand(ts),
        "transition" => transition(ts),
        "animation" => crate::grammar::animation::animation(ts),
        "animation-range" => crate::grammar::animation::range(ts),
        "scroll-timeline" => crate::grammar::animation::timelines(false, ts),
        "view-timeline" => crate::grammar::animation::timelines(true, ts),
        _ => Err(whole_msg(ts, format!("`{s}` is not supported"))),
    }
}

/// `transition: <property> <duration> <easing> <delay> [allow-discrete], …`.
fn transition(ts: &[T]) -> Result<Vec<Style>, Problem> {
    if ts.len() == 1 && ts[0].ident() == Some("none") {
        return Ok(vec![
            Style::TransitionProperty(Vec::new()),
            Style::TransitionDuration(vec![0.0]),
            Style::TransitionTimingFunction(vec![css_schema::Easing::Ease]),
            Style::TransitionDelay(vec![0.0]),
            Style::TransitionBehavior(vec![false]),
        ]);
    }
    let (mut props, mut durations, mut easings, mut delays, mut behaviors) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for item in commas(ts) {
        let (mut prop, mut times, mut easing, mut discrete) = (None, Vec::new(), None, false);
        for t in item {
            if let Ok(ms) = value::time(t) {
                times.push(ms);
                continue;
            }
            if t.ident() == Some("allow-discrete") || t.ident() == Some("normal") {
                discrete = t.ident() == Some("allow-discrete");
                continue;
            }
            if value::is_easing_function(t) {
                easing = Some(value::easing(t)?);
                continue;
            }
            if let Ok(e) = value::easing(t) {
                easing = Some(e);
                continue;
            }
            if prop.is_some() {
                return Err(t.problem("a transition names one property"));
            }
            prop = Some(targets(t)?);
        }
        if times.len() > 2 {
            return Err(whole_msg(item, "a transition has a duration and a delay"));
        }
        let targets = prop.unwrap_or_else(|| vec![TransitionTarget::All]);
        for target in targets {
            props.push(target);
            durations.push(times.first().copied().unwrap_or(0.0));
            delays.push(times.get(1).copied().unwrap_or(0.0));
            easings.push(easing.clone().unwrap_or(css_schema::Easing::Ease));
            behaviors.push(discrete);
        }
    }
    Ok(vec![
        Style::TransitionProperty(props),
        Style::TransitionDuration(durations),
        Style::TransitionTimingFunction(easings),
        Style::TransitionDelay(delays),
        Style::TransitionBehavior(behaviors),
    ])
}

#[cfg(all(test, feature = "compiler"))]
mod tests {
    use super::*;
    use crate::grammar::value::tokens;
    use css_schema::{Easing, TextStyle};

    fn decl(name: &str, value: &str) -> Result<Vec<Style>, Problem> {
        declaration(lookup(name)?, &tokens(value).unwrap())
    }

    /// `font`'s longhands without the ones it resets to their initial values.
    fn font_decl(value: &str) -> Result<Vec<Style>, Problem> {
        let resets = [
            Style::FontVariantCaps(css_schema::FontVariantCaps::Normal),
            Style::FontVariantNumeric(0),
            Style::FontVariantLigatures(0),
            Style::FontVariantPosition(css_schema::FontVariantPosition::Normal),
            Style::FontWidth(100.0),
            Style::FontKerning(css_schema::FontKerning::Auto),
            Style::FontOpticalSizing(css_schema::FontOpticalSizing::Auto),
        ];
        Ok(decl("font", value)?
            .into_iter()
            .filter(|s| !resets.contains(s))
            .collect())
    }

    #[test]
    fn lookup_tables_are_consistent() {
        for &s in SHORTHANDS {
            assert_eq!(shorthand_name(s), Some(s), "shorthand match missing `{s}`");
            assert!(StyleProp::from_name(s).is_none(), "shorthand `{s}` collides with longhand");
            assert!(logical(s).is_none(), "shorthand `{s}` collides with logical");
            assert_eq!(lookup(s).unwrap(), Prop::Short(s));
            assert!(!longhands_of(Prop::Short(s)).as_slice().is_empty(), "empty longhands for `{s}`");
        }
        for &p in StyleProp::ALL {
            if let Some(name) = p.name() {
                assert!(shorthand_name(name).is_none(), "longhand `{name}` collides with shorthand");
                assert!(logical(name).is_none(), "longhand `{name}` collides with logical");
                assert_eq!(lookup(name).unwrap(), Prop::Long(p));
                assert_eq!(lookup(&name.to_ascii_uppercase()).unwrap(), Prop::Long(p));
                assert_eq!(longhands_of(Prop::Long(p)).as_slice(), &[p]);
            }
        }
        for &(name, _) in DEFERRED {
            assert!(StyleProp::from_name(name).is_none());
            assert!(shorthand_name(name).is_none());
            assert!(lookup(name).is_err());
        }
    }

    #[test]
    fn shorthands_expand() {
        assert_eq!(decl("padding", "12px 16px").unwrap().len(), 4);
        // `font` sets every font longhand: the ones it doesn't name to their initial values.
        let normal = [
            Style::FontStyle(FontStyle::Normal),
            Style::LineHeight(LineHeight::Normal),
        ];
        assert_eq!(
            font_decl("var(--font-headline)").unwrap(),
            [Style::font(TextStyle::Headline).to_vec(), normal.to_vec()].concat()
        );
        assert_eq!(
            font_decl("600 var(--font-body)").unwrap(),
            [
                vec![
                    Style::FontSize(FontSize::Role(TextStyle::Body)),
                    Style::FontWeight(FontWeight::Number(600.0))
                ],
                normal.to_vec()
            ]
            .concat()
        );
        // Width, style and color of each side.
        assert_eq!(decl("border", "1px solid red").unwrap().len(), 12);
        assert_eq!(
            decl("transition", "opacity 150ms ease-out, transform 0.2s").unwrap(),
            [
                Style::TransitionProperty(vec![
                    TransitionTarget::Prop(StyleProp::Opacity),
                    TransitionTarget::Prop(StyleProp::Transform)
                ]),
                Style::TransitionDuration(vec![150.0, 200.0]),
                Style::TransitionTimingFunction(vec![Easing::EaseOut, Easing::Ease]),
                Style::TransitionDelay(vec![0.0, 0.0]),
                Style::TransitionBehavior(vec![false, false]),
            ]
        );
        // `allow-discrete` belongs to its item; a shorthand name sets it for each longhand.
        assert_eq!(
            decl("transition", "display 200ms allow-discrete, opacity 200ms").unwrap()[4],
            Style::TransitionBehavior(vec![true, false])
        );
        assert_eq!(
            decl("transition", "none").unwrap()[4],
            Style::TransitionBehavior(vec![false])
        );
        assert_eq!(
            decl("transition-behavior", "allow-discrete, normal").unwrap(),
            [Style::TransitionBehavior(vec![true, false])]
        );
        assert!(decl("transition-behavior", "discrete").is_err());
        assert_eq!(decl("padding-inline", "8px").unwrap().len(), 2);
        assert_eq!(
            decl("accent-color", "auto").unwrap(),
            [Style::AccentColor(css_schema::Color::Role(
                css_schema::ColorRole::Accent
            ))]
        );
    }

    /// Math in the text lengths: the core computes it with the font size.
    #[test]
    fn text_lengths_take_expressions() {
        use css_schema::Calc;
        let one = |name: &str, value: &str| {
            let mut d = decl(name, value).unwrap_or_else(|p| panic!("{name}: {}", p.message));
            assert_eq!(d.len(), 1, "{name}: {value}");
            d.remove(0)
        };
        for (name, value) in [
            ("font-size", "clamp(1.25rem, 5vw, 3rem)"),
            ("font-size", "calc(1rem + 1vw)"),
            ("font-size", "min(2rem, 5cqi)"),
            ("line-height", "calc(1em + 4px)"),
            ("letter-spacing", "calc(0.05em - 0.5px)"),
            ("word-spacing", "max(2px, 0.2em)"),
            ("text-underline-offset", "calc(10% + 1px)"),
            ("text-decoration-thickness", "calc(1px + 0.05em)"),
        ] {
            let p = StyleProp::from_name(name).unwrap();
            assert!(
                matches!(one(name, value), Style::Calc(q, _) if q == p),
                "{name}: {value}"
            );
        }
        assert!(matches!(
            one("text-indent", "calc(10% + 1em) hanging"),
            Style::TextIndentCalc(Calc::Sum(_), true, false)
        ));
        // Numbers alone are a number of `line-height`.
        assert_eq!(
            one("line-height", "calc(1.2 * 1.25)"),
            Style::LineHeight(LineHeight::Number(1.5))
        );
        // `font` and `text-decoration` take them too.
        let font = decl("font", "clamp(1rem, 4vw, 2rem)/calc(1em + 4px) serif").unwrap();
        assert!(matches!(font[0], Style::Calc(StyleProp::FontSize, _)));
        assert!(matches!(
            font[1],
            Style::FontWeight(FontWeight::Number(400.0))
        ));
        assert!(matches!(font[3], Style::Calc(StyleProp::LineHeight, _)));
        let deco = decl("text-decoration", "underline calc(1px + 0.1em)").unwrap();
        assert!(matches!(
            deco[3],
            Style::Calc(StyleProp::TextDecorationThickness, _)
        ));
        // A text length is of the font: no `env()`; the spacings take no percentage.
        assert!(
            decl("font-size", "calc(1rem + env(safe-area-inset-top))")
                .unwrap_err()
                .message
                .contains("env()")
        );
        assert!(
            decl("letter-spacing", "calc(1px + 10%)")
                .unwrap_err()
                .message
                .contains("no percentage")
        );
    }

    #[test]
    fn text_properties() {
        use css_schema::{Color, ColorRole};
        let one = |name: &str, value: &str| {
            let mut d = decl(name, value).unwrap_or_else(|p| panic!("{name}: {}", p.message));
            assert_eq!(d.len(), 1, "{name}: {value}");
            d.remove(0)
        };
        assert_eq!(
            one("line-height", "1.4"),
            Style::LineHeight(LineHeight::Number(1.4))
        );
        assert_eq!(
            one("line-height", "150%"),
            Style::LineHeight(LineHeight::Percent(150.0))
        );
        assert_eq!(
            one("line-height", "1.5rem"),
            Style::LineHeight(LineHeight::Length(Length::rem(1.5)))
        );
        assert_eq!(
            one("line-height", "normal"),
            Style::LineHeight(LineHeight::Normal)
        );
        for bad in ["-1", "-2px", "auto", "1 2"] {
            assert!(decl("line-height", bad).is_err(), "{bad}");
        }
        assert_eq!(one("letter-spacing", "normal"), Style::LetterSpacing(None));
        assert_eq!(
            one("letter-spacing", "-0.5px"),
            Style::LetterSpacing(Some(Length::px(-0.5)))
        );
        assert!(decl("letter-spacing", "2").is_err());
        assert_eq!(
            one("font-style", "italic"),
            Style::FontStyle(FontStyle::Italic)
        );
        assert!(
            decl("font-style", "oblique")
                .unwrap_err()
                .help
                .unwrap()
                .contains("italic")
        );
        assert_eq!(
            one("text-decoration-line", "line-through underline"),
            Style::TextDecorationLine(3)
        );
        assert_eq!(
            one("text-decoration-line", "none"),
            Style::TextDecorationLine(0)
        );
        for bad in ["none underline", "wavy"] {
            assert!(decl("text-decoration-line", bad).is_err(), "{bad}");
        }
        // `overline` and `wavy`.
        assert_eq!(
            one("text-decoration-line", "overline"),
            Style::TextDecorationLine(TextDecorationLine::OVERLINE)
        );
        assert_eq!(
            one("text-decoration-style", "wavy"),
            Style::TextDecorationStyle(TextDecorationStyle::Wavy)
        );
        assert_eq!(
            decl("text-decoration", "underline dotted var(--system-red) 2px").unwrap(),
            [
                Style::TextDecorationLine(TextDecorationLine::UNDERLINE),
                Style::TextDecorationStyle(TextDecorationStyle::Dotted),
                Style::TextDecorationColor(Color::Role(ColorRole::SystemRed)),
                Style::TextDecorationThickness(css_schema::Thickness::Length(
                    css_schema::LengthPercentage::Length(Length::px(2.0))
                )),
            ]
        );
        // The shorthand resets what it doesn't name: no line, `solid`, `currentcolor`.
        assert_eq!(
            decl("text-decoration", "none").unwrap(),
            [
                Style::TextDecorationLine(0),
                Style::TextDecorationStyle(TextDecorationStyle::Solid),
                Style::TextDecorationColor(Color::Current),
                Style::TextDecorationThickness(css_schema::Thickness::Auto),
            ]
        );
        assert_eq!(
            decl("text-decoration", "red line-through underline").unwrap()[0],
            Style::TextDecorationLine(3)
        );
        for bad in ["underline solid dotted", "red blue", "underline 2px 3px"] {
            assert!(decl("text-decoration", bad).is_err(), "{bad}");
        }
        assert_eq!(
            one("overflow-wrap", "anywhere"),
            Style::OverflowWrap(OverflowWrap::Anywhere)
        );
        assert_eq!(
            one("word-wrap", "break-word"),
            Style::OverflowWrap(OverflowWrap::BreakWord)
        );
        assert_eq!(
            one("word-break", "keep-all"),
            Style::WordBreak(WordBreak::KeepAll)
        );
        assert!(
            decl("word-break", "break-word")
                .unwrap_err()
                .help
                .unwrap()
                .contains("overflow-wrap: anywhere")
        );
        assert_eq!(one("hyphens", "auto"), Style::Hyphens(Hyphens::Auto));
        assert_eq!(
            one("text-transform", "uppercase"),
            Style::TextTransform(TextTransform::Uppercase)
        );
        assert!(
            decl("text-transform", "upercase")
                .unwrap_err()
                .help
                .unwrap()
                .contains("uppercase")
        );
        assert!(lookup("text-decoration-thickness").is_ok());
    }

    #[test]
    fn box_shadow_and_currentcolor() {
        use css_schema::{Color, ColorRole};
        let px = Length::px;
        let black = Color::rgb(0, 0, 0);
        assert_eq!(
            decl("box-shadow", "none").unwrap(),
            [Style::BoxShadow(vec![])]
        );
        assert_eq!(
            decl("box-shadow", "0 2px 8px black").unwrap(),
            [Style::BoxShadow(vec![BoxShadow {
                x: px(0.0),
                y: px(2.0),
                blur: px(8.0),
                spread: px(0.0),
                color: black.clone(),
                inset: false,
            }])]
        );
        // `inset` and the color on either side of the lengths; a spread; no color.
        assert_eq!(
            decl(
                "box-shadow",
                "inset 0 1px 3px -1px var(--separator), #000 1px 1px inset, 0 0 0 2px"
            )
            .unwrap(),
            [Style::BoxShadow(vec![
                BoxShadow {
                    x: px(0.0),
                    y: px(1.0),
                    blur: px(3.0),
                    spread: px(-1.0),
                    color: Color::Role(ColorRole::Separator),
                    inset: true,
                },
                BoxShadow {
                    x: px(1.0),
                    y: px(1.0),
                    blur: px(0.0),
                    spread: px(0.0),
                    color: black,
                    inset: true,
                },
                BoxShadow {
                    x: px(0.0),
                    y: px(0.0),
                    blur: px(0.0),
                    spread: px(2.0),
                    color: Color::Current,
                    inset: false,
                },
            ])]
        );
        for bad in [
            "2px",
            "1px 2px 3px 4px 5px",
            "0 2px -1px",
            "0 2px red blue",
            "inset 0 2px inset",
            "0 2px, , 0 1px",
            "0 2px 50%",
            "0 red 2px",
            "0 calc(1px + 10%)",
            "auto",
        ] {
            assert!(decl("box-shadow", bad).is_err(), "{bad}");
        }
        // Up to 255 shadows, expressions among their lengths.
        let many = vec!["0 1px"; 255].join(", ");
        assert!(
            matches!(decl("box-shadow", &many).unwrap()[0], Style::BoxShadow(ref v) if v.len() == 255)
        );
        let more = vec!["0 1px"; 256].join(", ");
        assert!(
            decl("box-shadow", &more)
                .unwrap_err()
                .message
                .contains("255")
        );
        assert!(matches!(
            decl("box-shadow", "0 calc(1rem + 2px) 4px red").unwrap()[0],
            Style::Shadows(StyleProp::BoxShadow, ref v) if v.len() == 1
        ));
        // `text-shadow`: no spread, no `inset`.
        assert!(matches!(
            decl("text-shadow", "0 1px 2px rgb(0 0 0 / 0.3), 1px 1px red").unwrap()[0],
            Style::Shadows(StyleProp::TextShadow, ref v) if v.len() == 2
        ));
        for bad in ["0 1px 2px 3px", "inset 0 1px"] {
            assert!(decl("text-shadow", bad).is_err(), "{bad}");
        }
        // `currentcolor` is a color.
        assert_eq!(
            decl("background-color", "currentcolor").unwrap(),
            [Style::BackgroundColor(Color::Current)]
        );
        assert_eq!(
            decl("border-color", "currentColor").unwrap()[0],
            Style::BorderTopColor(Color::Current)
        );
    }

    #[test]
    fn the_font_shorthand_s_new_parts() {
        let all = decl("font", "small-caps condensed 600 1rem Inter").unwrap();
        assert!(all.contains(&Style::FontVariantCaps(
            css_schema::FontVariantCaps::SmallCaps
        )));
        assert!(all.contains(&Style::FontWidth(75.0)));
        // It resets the rest, as CSS Fonts 4.
        assert!(all.contains(&Style::FontVariantNumeric(0)));
        assert_eq!(
            lookup("font-stretch").unwrap(),
            Prop::Long(StyleProp::FontWidth)
        );
    }

    #[test]
    fn the_font_shorthand() {
        assert_eq!(
            font_decl("italic 600 1rem/1.4").unwrap(),
            [
                Style::FontSize(FontSize::Length(Length::rem(1.0))),
                Style::FontWeight(FontWeight::Number(600.0)),
                Style::FontStyle(FontStyle::Italic),
                Style::LineHeight(LineHeight::Number(1.4)),
            ]
        );
        // The order of style and weight is free; `normal` is either of them.
        assert_eq!(
            font_decl("700 italic 17px").unwrap()[1..3],
            [
                Style::FontWeight(FontWeight::Number(700.0)),
                Style::FontStyle(FontStyle::Italic)
            ]
        );
        assert_eq!(
            font_decl("normal 1rem / 24px").unwrap(),
            [
                Style::FontSize(FontSize::Length(Length::rem(1.0))),
                Style::FontWeight(FontWeight::Number(400.0)),
                Style::FontStyle(FontStyle::Normal),
                Style::LineHeight(LineHeight::Length(Length::px(24.0))),
            ]
        );
        assert_eq!(
            font_decl("var(--font-body)/1.2").unwrap()[3],
            Style::LineHeight(LineHeight::Number(1.2))
        );
        for bad in [
            "italic",
            "600",
            "italic italic 1rem",
            "600 700 1rem",
            "1rem/",
            "1rem/1.2 1.4",
            "oblique 1rem",
        ] {
            assert!(font_decl(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn stacking() {
        assert_eq!(
            decl("box-sizing", "content-box").unwrap(),
            [Style::BoxSizing(BoxSizing::ContentBox)]
        );
        assert_eq!(
            decl("box-sizing", "border-box").unwrap(),
            [Style::BoxSizing(BoxSizing::BorderBox)]
        );
        assert!(decl("box-sizing", "padding-box").is_err());
        assert_eq!(decl("z-index", "auto").unwrap(), [Style::ZIndex(None)]);
        assert_eq!(decl("z-index", "-2").unwrap(), [Style::ZIndex(Some(-2))]);
        assert_eq!(decl("z-index", "10").unwrap(), [Style::ZIndex(Some(10))]);
        for bad in ["1.5", "top", "2px", "1 2"] {
            assert!(decl("z-index", bad).is_err(), "{bad}");
        }
        assert!(
            decl("z-index", "1.5")
                .unwrap_err()
                .message
                .contains("`auto` or an integer")
        );
        assert_eq!(
            decl("position", "static").unwrap(),
            [Style::Position(Position::Static)]
        );
    }

    #[test]
    fn borders_and_outlines() {
        use css_schema::LineStyle as L;
        let styles: Vec<Style> = decl("border", "2px dashed")
            .unwrap()
            .into_iter()
            .filter(|d| d.prop().read_by_layout() && !d.prop().name().unwrap().ends_with("width"))
            .collect();
        assert_eq!(styles, Style::border_style(L::Dashed));
        // As CSS: no style is `none`, no width `medium`, no color `currentcolor`.
        let b = decl("border-top", "red").unwrap();
        assert_eq!(
            b,
            [
                Style::BorderTopWidth(Length::px(3.0)),
                Style::BorderTopStyle(L::None),
                Style::BorderTopColor(css_schema::Color::rgb(255, 0, 0))
            ]
        );
        assert_eq!(
            decl("border-style", "solid none double").unwrap(),
            [
                Style::BorderTopStyle(L::Solid),
                Style::BorderRightStyle(L::None),
                Style::BorderBottomStyle(L::Double),
                Style::BorderLeftStyle(L::None)
            ]
        );
        assert_eq!(
            decl("outline", "2px solid var(--accent)").unwrap(),
            [
                Style::OutlineWidth(Length::px(2.0)),
                Style::OutlineStyle(L::Solid),
                Style::OutlineColor(Some(css_schema::Color::Role(
                    css_schema::ColorRole::Accent
                )))
            ]
        );
        assert_eq!(
            decl("outline", "auto").unwrap()[1..],
            [Style::OutlineStyle(L::Auto), Style::OutlineColor(None)]
        );
        assert_eq!(
            decl("outline-offset", "-2px").unwrap(),
            [Style::OutlineOffset(Length::px(-2.0))]
        );
        let e = |p: &str, v: &str| decl(p, v).unwrap_err().message;
        assert!(e("border-style", "auto").contains("outline-style"));
        assert!(e("outline-style", "hidden").contains("none"));
        assert!(e("border", "1px solid dashed").contains("one style"));
        assert!(e("border-width", "-1px").contains("negative"));
        assert!(
            decl("border-style", "sold")
                .unwrap_err()
                .help
                .unwrap()
                .contains("solid")
        );
    }

    #[test]
    fn radii_and_corner_shape() {
        use StyleProp as P;
        use css_schema::LengthPercentage as Lp;
        let px = |v: f32| Lp::Length(Length::px(v));
        // One length per corner stays the plain declaration.
        assert_eq!(
            decl("border-radius", "12px").unwrap(),
            Style::border_radius(Length::px(12.0))
        );
        assert_eq!(
            decl("border-radius", "50%").unwrap(),
            CORNERS.map(|p| Style::Radius(p, Lp::Percent(50.0), Lp::Percent(50.0)))
        );
        // Horizontal radii, a slash, vertical radii, each expanded as CSS expands them.
        assert_eq!(
            decl("border-radius", "40px 10px / 20px").unwrap(),
            [
                Style::Radius(P::BorderTopLeftRadius, px(40.0), px(20.0)),
                Style::Radius(P::BorderTopRightRadius, px(10.0), px(20.0)),
                Style::Radius(P::BorderBottomRightRadius, px(40.0), px(20.0)),
                Style::Radius(P::BorderBottomLeftRadius, px(10.0), px(20.0)),
            ]
        );
        assert_eq!(
            decl("border-top-left-radius", "40px 20%").unwrap(),
            [Style::Radius(
                P::BorderTopLeftRadius,
                px(40.0),
                Lp::Percent(20.0)
            )]
        );
        assert_eq!(
            decl("border-top-left-radius", "8px 8px").unwrap(),
            [Style::BorderTopLeftRadius(Length::px(8.0))]
        );
        for bad in [
            "-4px",
            "-10%",
            "1px 2px 3px",
            "calc(env(safe-area-inset-top) + 2px)",
            "auto",
        ] {
            assert!(decl("border-top-left-radius", bad).is_err(), "{bad}");
        }
        // An expression of the box's sides.
        assert!(matches!(
            decl("border-top-left-radius", "calc(50% - 4px)").unwrap().as_slice(),
            [Style::RadiusCalc(P::BorderTopLeftRadius, h, v)] if h == v
        ));
        assert!(matches!(
            decl("border-radius", "min(12px, 10%) / 8px")
                .unwrap()
                .as_slice(),
            [Style::RadiusCalc(_, _, css_schema::Calc::Length(_)), ..]
        ));
        for bad in ["1px / ", "/ 2px", "1px / 2px / 3px", "1px 2px 3px 4px 5px"] {
            assert!(decl("border-radius", bad).is_err(), "{bad}");
        }
        assert_eq!(
            decl("corner-shape", "squircle").unwrap(),
            [Style::CornerShape(CornerShape::Squircle)]
        );
        assert_eq!(
            decl("corner-shape", "round").unwrap(),
            [Style::CornerShape(CornerShape::Round)]
        );
        assert!(decl("corner-shape", "round squircle").is_err());
        assert!(
            decl("corner-shape", "squirle")
                .unwrap_err()
                .help
                .unwrap()
                .contains("squircle")
        );
    }

    #[test]
    fn names_get_hints() {
        assert_eq!(
            lookup("colr").unwrap_err().help.unwrap(),
            "did you mean `color`?"
        );
        assert!(
            lookup("backgroundColor")
                .unwrap_err()
                .help
                .unwrap()
                .contains("background-color")
        );
        assert!(
            lookup("marginHorizontal")
                .unwrap_err()
                .help
                .unwrap()
                .contains("margin-inline")
        );
        // `animation` is a shorthand; a property left out keeps its hint.
        assert!(matches!(lookup("animation"), Ok(Prop::Short("animation"))));
        assert!(
            lookup("view-transition-class")
                .unwrap_err()
                .message
                .contains("not in this version")
        );
    }

    /// `-nuc-frame` is a transition target, never part of `all`.
    #[test]
    fn frame_is_a_transition_target() {
        assert_eq!(
            decl("transition", "-nuc-frame 300ms -nuc-spring(0.15)").unwrap()[0],
            Style::TransitionProperty(vec![TransitionTarget::Prop(StyleProp::Frame)])
        );
        assert_eq!(
            decl("transition-property", "opacity, -nuc-frame").unwrap(),
            [Style::TransitionProperty(vec![
                TransitionTarget::Prop(StyleProp::Opacity),
                TransitionTarget::Prop(StyleProp::Frame)
            ])]
        );
        let e = decl("transition", "opacity 1s steps(1, jump-none)").unwrap_err();
        assert!(e.message.contains("jump-none"), "{}", e.message);
    }
}

/// `color-scheme: normal | [light | dark]+ | only …` (CSS Color Adjust): the schemes
/// allowed, `only` dropped (no forced colors on a native platform).
fn color_scheme(ts: &[T]) -> Result<css_schema::SchemeAllow, Problem> {
    use css_schema::SchemeAllow;
    let help = "`color-scheme` takes `normal`, `light`, `dark` or `light dark`";
    let words: Vec<String> = ts
        .iter()
        .map(|t| {
            t.ident()
                .map(str::to_ascii_lowercase)
                .ok_or_else(|| t.problem("expected a scheme").help(help))
        })
        .collect::<Result<_, _>>()?;
    if words.is_empty() {
        return Err(Problem::new(0, 1, "`color-scheme` takes a value").help(help));
    }
    if words == ["normal"] {
        return Ok(SchemeAllow::Normal);
    }
    let (mut light, mut dark) = (false, false);
    for (w, t) in words.iter().zip(ts) {
        match w.as_str() {
            "light" => light = true,
            "dark" => dark = true,
            "only" => {}
            "normal" => return Err(t.problem("`normal` stands alone").help(help)),
            _ => {
                return Err(t
                    .problem(format!("`{w}` is not a scheme nucss knows"))
                    .help(help));
            }
        }
    }
    Ok(match (light, dark) {
        (true, true) => SchemeAllow::LightDark,
        (false, true) => SchemeAllow::Dark,
        (true, false) => SchemeAllow::Light,
        // `only` alone.
        (false, false) => return Err(Problem::new(0, 1, "`only` names a scheme").help(help)),
    })
}

/// `container-type: normal | size | inline-size`.
fn container_type(ts: &[T]) -> Result<css_schema::ContainerType, Problem> {
    let help = "`container-type` takes `normal`, `size` or `inline-size`";
    match ts {
        [t] => t
            .ident()
            .and_then(|w| css_schema::ContainerType::from_name(&w.to_ascii_lowercase()))
            .ok_or_else(|| t.problem("expected a container type").help(help)),
        _ => Err(whole_msg(ts, "`container-type` takes one keyword").help(help)),
    }
}

/// `container-name: none | <custom-ident>+`.
fn container_names(ts: &[T]) -> Result<Vec<String>, Problem> {
    let help = "`container-name` takes `none` or names: `container-name: sidebar card`";
    if let [t] = ts
        && t.ident().is_some_and(|w| w.eq_ignore_ascii_case("none"))
    {
        return Ok(Vec::new());
    }
    if ts.is_empty() {
        return Err(Problem::new(0, 1, "`container-name` takes a value").help(help));
    }
    ts.iter()
        .map(|t| match t.ident() {
            Some(w)
                if !matches!(
                    w.to_ascii_lowercase().as_str(),
                    "none" | "and" | "or" | "not" | "initial" | "inherit" | "unset" | "default"
                ) =>
            {
                Ok(w.to_owned())
            }
            _ => Err(t.problem("expected a name").help(help)),
        })
        .collect()
}
