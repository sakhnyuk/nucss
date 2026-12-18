//! `@media` conditions.

use css_schema::{
    ColorScheme, Contrast, Ext, Hover, Length, MediaFeature, MediaQuery, Orientation, Platform,
    Pointer,
};

use crate::error::{Problem, did_you_mean};
use crate::value::{self, T, Tok};

const FEATURES: [&str; 23] = [
    "prefers-color-scheme",
    "prefers-contrast",
    "prefers-reduced-motion",
    "prefers-reduced-transparency",
    "min-width",
    "max-width",
    "width",
    "min-height",
    "max-height",
    "height",
    "min-aspect-ratio",
    "max-aspect-ratio",
    "aspect-ratio",
    "orientation",
    "hover",
    "any-hover",
    "pointer",
    "any-pointer",
    "platform",
    "inline-size",
    "min-resolution",
    "max-resolution",
    "resolution",
];

/// The features that are compared (`width >= 600px`), and their `min-` / `max-` forms.
const RANGES: [&str; 4] = ["width", "height", "aspect-ratio", "resolution"];

/// Whether a feature is `resolution`'s: an engine answers it only from the device pixel ratio.
fn is_resolution(f: Option<&MediaFeature>) -> bool {
    matches!(
        f,
        Some(MediaFeature::MinResolution(_) | MediaFeature::MaxResolution(_))
    )
}

/// The first word of `ts` (at any depth) that `pred` accepts.
fn word_in<'t>(ts: &'t [T], pred: &dyn Fn(&str) -> bool) -> Option<&'t T> {
    ts.iter().find_map(|t| match &t.tok {
        Tok::Ident(w) if pred(w) => Some(t),
        Tok::Func(_, args) => args.iter().find_map(|arg| word_in(arg, pred)),
        _ => None,
    })
}

fn feature(f: MediaFeature) -> MediaQuery {
    MediaQuery::Feature(Ext::Known(f))
}

fn never() -> MediaQuery {
    MediaQuery::Any(Vec::new())
}

/// The media types CSS had and deprecated (Media Queries 4 §2.3): valid, and never matching.
const DEPRECATED_TYPES: [&str; 8] = [
    "tty", "tv", "projection", "handheld", "braille", "embossed", "aural", "speech",
];

/// The token of `ts` (at any depth) that starts at `offset`.
fn token_at(ts: &[T], offset: usize) -> Option<&T> {
    ts.iter().find_map(|t| {
        if t.at == offset {
            return Some(t);
        }
        match &t.tok {
            Tok::Func(_, args) => args.iter().find_map(|arg| token_at(arg, offset)),
            _ => None,
        }
    })
}

/// A query this compiler refused at a word CSS has: a media feature it has no answer to
/// (`forced-colors`, `scripting`), a media type of old. Such a query is `not all`, as in a
/// browser that doesn't know the feature (Media Queries 4 §3.2): the note says so.
fn unanswered(ts: &[T], p: &Problem) -> Option<Problem> {
    let word = token_at(ts, p.offset)?.ident()?;
    if DEPRECATED_TYPES.contains(&word) {
        return Some(Problem::new(
            p.offset,
            p.len,
            format!("`{word}` is a media type no device has any more: this query is false"),
        ));
    }
    (!FEATURES.contains(&word) && crate::standing::media_feature(word)).then(|| {
        Problem::new(
            p.offset,
            p.len,
            format!("nucss has no answer to the media feature `{word}`: this query is false here"),
        )
    })
}

/// The condition of an `@media` prelude; offsets are in the prelude's text. `resolution` is
/// answered only where noted ([`parse_noting`]).
#[cfg(test)]
pub(crate) fn parse(text: &str) -> Result<MediaQuery, Problem> {
    parse_noting(text, &mut Vec::new(), false)
}

/// The condition of an `@media` prelude, with what is CSS and false here said in `notes`.
/// `resolution`: the engine knows the device pixel ratio (both React Native profiles do); without it,
/// a query that reads `resolution` is false, with a note.
pub(crate) fn parse_noting(
    text: &str,
    notes: &mut Vec<Problem>,
    resolution: bool,
) -> Result<MediaQuery, Problem> {
    let ts = value::tokens(text)?;
    if ts.is_empty() {
        return Err(Problem::new(0, 1, "`@media` needs a condition"));
    }
    let queries = ts
        .split(|t| t.tok == Tok::Comma)
        .map(|item| match query(item) {
            Err(p) => match unanswered(item, &p) {
                Some(note) => {
                    notes.push(note);
                    Ok(never())
                }
                None => Err(p),
            },
            Ok(q) if !resolution && reads(&q, &is_resolution) => {
                let at = word_in(item, &|w| w.ends_with("resolution"));
                let (offset, len) = at.map_or((0, text.len().max(1)), |t| (t.at, t.len));
                let word = at.and_then(T::ident).unwrap_or("resolution");
                notes.push(Problem::new(
                    offset,
                    len,
                    format!("nucss has no answer to the media feature `{word}`: this query is false here"),
                ));
                Ok(never())
            }
            ok => ok,
        })
        .collect::<Result<Vec<_>, _>>()?;
    let q = if queries.len() == 1 {
        queries.into_iter().next().unwrap_or_else(never)
    } else {
        MediaQuery::Any(queries)
    };
    if reads(&q, &|f| f.is_none()) {
        return Err(
            Problem::new(0, text.len().max(1), "`style()` is a query of `@container`")
                .help("`@container style(--x: y)` reads a container's custom property"),
        );
    }
    Ok(q)
}

/// The prelude of `@container`: an optional `container-name` and a
/// condition of size features — `width` / `inline-size`, `height` / `block-size`,
/// `aspect-ratio`, `orientation` — and style queries, `style(--x: y)`.
pub(crate) fn parse_container(text: &str) -> Result<css_schema::ContainerQuery, Problem> {
    let ts = value::tokens(text)?;
    let (name, rest) = match ts.first() {
        Some(t)
            if t.ident().is_some_and(|w| {
                !matches!(w.to_ascii_lowercase().as_str(), "not" | "and" | "or")
            }) =>
        {
            (t.ident().map(str::to_owned), &ts[1..])
        }
        _ => (None, &ts[..]),
    };
    if rest.is_empty() {
        return Err(
            Problem::new(0, text.len().max(1), "`@container` needs a condition")
                .help("`@container (width >= 400px)`, or `@container card (width >= 400px)`"),
        );
    }
    let rest = logical(rest);
    let condition = condition(&rest)?;
    let size_only = |f: Option<&MediaFeature>| {
        f.is_some_and(|f| {
            !matches!(
                f,
                MediaFeature::MinWidth(_)
                    | MediaFeature::MaxWidth(_)
                    | MediaFeature::MinHeight(_)
                    | MediaFeature::MaxHeight(_)
                    | MediaFeature::MinAspectRatio(_)
                    | MediaFeature::MaxAspectRatio(_)
                    | MediaFeature::Orientation(_)
            )
        })
    };
    if reads(&condition, &size_only) {
        return Err(Problem::new(
            0,
            text.len().max(1),
            "`@container` queries a container's size or its custom properties",
        )
        .help("the preferences, the pointers and `platform` are features of `@media`"));
    }
    Ok(css_schema::ContainerQuery { name, condition })
}

/// `inline-size` and `block-size` as `width` and `height` (text runs horizontally).
fn logical(ts: &[T]) -> Vec<T> {
    ts.iter()
        .map(|t| {
            let mut t = t.clone();
            match &mut t.tok {
                Tok::Ident(w) => {
                    let to = match w.as_str() {
                        "inline-size" => Some("width"),
                        "block-size" => Some("height"),
                        "min-inline-size" => Some("min-width"),
                        "max-inline-size" => Some("max-width"),
                        "min-block-size" => Some("min-height"),
                        "max-block-size" => Some("max-height"),
                        _ => None,
                    };
                    if let Some(to) = to {
                        *w = to.to_owned();
                    }
                }
                // Only rewrite inside parenthesized groups `(...)`, never inside `style(...)` or
                // other named functions.
                Tok::Func(name, args) if name.is_empty() => {
                    for a in args.iter_mut() {
                        *a = logical(a);
                    }
                }
                _ => {}
            }
            t
        })
        .collect()
}

/// Whether some feature of a condition is `pred`'s: `Some(feature)`, or `None` for a style
/// query.
fn reads(q: &MediaQuery, pred: &dyn Fn(Option<&MediaFeature>) -> bool) -> bool {
    let mut any = false;
    visit(q, &mut |f| any |= pred(f));
    any
}

fn visit(q: &MediaQuery, f: &mut dyn FnMut(Option<&MediaFeature>)) {
    match q {
        MediaQuery::All(qs) | MediaQuery::Any(qs) => qs.iter().for_each(|q| visit(q, f)),
        MediaQuery::Not(q) => visit(q, f),
        MediaQuery::Feature(Ext::Known(x)) => f(Some(x)),
        MediaQuery::Style { .. } => f(None),
        _ => {}
    }
}

/// Can the condition have this truth value on the given host? Only the
/// platform is fixed. Leave runtime features and @supports to the engine.
fn possible(q: &MediaQuery, host: Platform, want: bool) -> bool {
    match q {
        MediaQuery::Feature(Ext::Known(MediaFeature::Platform(p))) => (*p == host) == want,
        MediaQuery::Not(inner) => possible(inner, host, !want),
        MediaQuery::All(parts) | MediaQuery::Any(parts) => {
            if matches!(q, MediaQuery::All(_)) == want {
                parts.iter().all(|p| possible(p, host, want))
            } else {
                parts.iter().any(|p| possible(p, host, want))
            }
        }
        _ => true,
    }
}

/// Nested blocks must all match the same platform. Without a specific Metro
/// target a Fabric sheet must work on both iOS and Android.
pub(crate) fn unreachable_on_fabric(conditions: &[MediaQuery], target: Option<Platform>) -> bool {
    // A standalone false @supports or media type isn't a platform guard.
    let matches = |host| conditions.iter().all(|q| possible(q, host, true));
    conditions.iter().any(|q| reads(q, &|f| matches!(f, Some(MediaFeature::Platform(_)))))
        && !match target {
            Some(host) => matches(host),
            None => matches(Platform::Ios) || matches(Platform::Android),
        }
}

fn query(ts: &[T]) -> Result<MediaQuery, Problem> {
    let Some(first) = ts.first() else {
        return Err(Problem::new(0, 1, "an empty media query"));
    };
    let mut i = 0;
    let mut negate = false;
    match first.ident() {
        Some("only") => i = 1,
        Some("not") if ts.get(1).and_then(T::ident).is_some() => {
            negate = true;
            i = 1;
        }
        _ => {}
    }
    let base = if let Some(media_type) = ts.get(i).and_then(T::ident).filter(|w| *w != "not") {
        let t = &ts[i];
        let ok = match media_type {
            "all" | "screen" => true,
            "print" | "speech" => false,
            _ => {
                return Err(t
                    .problem(format!("`{media_type}` is not a media type"))
                    .maybe_help(did_you_mean(media_type, ["all", "screen"])));
            }
        };
        i += 1;
        let mut parts = vec![if ok {
            MediaQuery::All(Vec::new())
        } else {
            never()
        }];
        while i < ts.len() {
            if ts[i].ident() != Some("and") {
                return Err(ts[i].problem("expected `and`"));
            }
            parts.push(in_parens(
                ts.get(i + 1)
                    .ok_or_else(|| ts[i].problem("`and` needs a condition"))?,
            )?);
            i += 2;
        }
        all(parts)
    } else {
        condition(&ts[i..])?
    };
    Ok(if negate {
        MediaQuery::Not(Box::new(base))
    } else {
        base
    })
}

fn all(mut parts: Vec<MediaQuery>) -> MediaQuery {
    parts.retain(|p| *p != MediaQuery::All(Vec::new()));
    match parts.len() {
        0 => MediaQuery::All(Vec::new()),
        1 => parts.remove(0),
        _ => MediaQuery::All(parts),
    }
}

fn condition(ts: &[T]) -> Result<MediaQuery, Problem> {
    let Some(first) = ts.first() else {
        return Err(Problem::new(0, 1, "a condition is missing"));
    };
    if first.ident() == Some("not") {
        let [_, c] = ts else {
            return Err(first.problem("`not` takes one condition in parentheses"));
        };
        return Ok(MediaQuery::Not(Box::new(in_parens(c)?)));
    }
    let mut parts = vec![in_parens(first)?];
    let mut op: Option<&str> = None;
    let mut i = 1;
    while i < ts.len() {
        let word = ts[i]
            .ident()
            .filter(|w| *w == "and" || *w == "or")
            .ok_or_else(|| ts[i].problem("expected `and` or `or`"))?;
        if op.is_some_and(|o| o != word) {
            return Err(ts[i].problem("`and` and `or` can't mix without parentheses"));
        }
        op = Some(word);
        parts.push(in_parens(
            ts.get(i + 1)
                .ok_or_else(|| ts[i].problem("a condition is missing"))?,
        )?);
        i += 2;
    }
    Ok(match op {
        Some("or") => MediaQuery::Any(parts),
        _ => all(parts),
    })
}

fn in_parens(t: &T) -> Result<MediaQuery, Problem> {
    let Tok::Func(name, args) = &t.tok else {
        return Err(
            t.problem("expected a condition in parentheses: `(prefers-color-scheme: dark)`")
        );
    };
    if name == "style" {
        return style_query(t, args);
    }
    if !name.is_empty() {
        return Err(t.problem(format!("`{name}()` is not a media condition")));
    }
    let inner: Vec<T> = args.iter().flatten().cloned().collect();
    // A nested condition: `((a) or (b))`.
    if inner
        .first()
        .is_some_and(|t| matches!(&t.tok, Tok::Func(n, _) if n.is_empty()))
        || inner.first().and_then(T::ident) == Some("not")
    {
        return condition(&inner);
    }
    media_feature(&inner, t)
}

/// `style(--x: value)` and `style(--x)`: a container's custom property.
fn style_query(t: &T, args: &[Vec<T>]) -> Result<MediaQuery, Problem> {
    let help = "`style(--name: value)`, or `style(--name)` for a property that has a value";
    let ts: Vec<&T> = args.iter().flatten().collect();
    let Some(name) = ts
        .first()
        .and_then(|t| t.ident())
        .filter(|n| n.starts_with("--"))
    else {
        return Err(t
            .problem("a style query names a custom property")
            .help(help));
    };
    let value = match ts.get(1).map(|t| &t.tok) {
        None => None,
        Some(Tok::Colon) => {
            let rest: Vec<T> = ts[2..].iter().map(|t| (*t).clone()).collect();
            if rest.is_empty() {
                return Err(t.problem("a style query compares with a value").help(help));
            }
            Some(crate::grammar::to_wire(&rest))
        }
        Some(_) => return Err(ts[1].problem("expected `:`").help(help)),
    };
    Ok(MediaQuery::Style {
        name: name.to_owned(),
        value,
    })
}

/// A length of a media feature: viewport units are of the surface, container units of
/// the small viewport — a media query has no container (CSS Contain 3 §6).
fn width_len(t: &T) -> Result<Length, Problem> {
    value::length(t)
}

fn media_feature(ts: &[T], whole: &T) -> Result<MediaQuery, Problem> {
    // A ratio is one value: `16/9`.
    let folded = ratios(ts);
    let ts = folded.as_slice();
    let Some(name_t) = ts.first() else {
        return Err(whole.problem("an empty condition"));
    };
    // A range starting with a value: `600px <= width`, `600px <= width <= 900px`.
    if !matches!(name_t.tok, Tok::Ident(_)) {
        return range_from_value(ts, whole);
    }
    let Some(name) = name_t.ident() else {
        return Err(name_t.problem("expected a media feature"));
    };
    match ts.get(1).map(|t| &t.tok) {
        None => boolean(name, name_t),
        Some(Tok::Colon) => {
            let v = match &ts[2..] {
                [v] => v,
                _ => return Err(whole.problem(format!("`{name}` takes one value"))),
            };
            plain(name, name_t, v)
        }
        Some(Tok::Delim('<' | '>' | '=')) => range_from_name(ts, whole),
        _ => Err(ts[1].problem("expected `:`")),
    }
}

/// `a / b` folded into one number, the ratio (the `aspect-ratio` media feature).
fn ratios(ts: &[T]) -> Vec<T> {
    let mut out: Vec<T> = Vec::with_capacity(ts.len());
    let mut i = 0;
    while i < ts.len() {
        if let (Tok::Number(a), Some(Tok::Slash), Some(Tok::Number(b))) = (
            &ts[i].tok,
            ts.get(i + 1).map(|t| &t.tok),
            ts.get(i + 2).map(|t| &t.tok),
        ) {
            let end = ts[i + 2].at + ts[i + 2].len;
            out.push(T {
                tok: Tok::Number(if *b != 0.0 { a / b } else { f32::INFINITY }),
                at: ts[i].at,
                len: end - ts[i].at,
            });
            i += 3;
        } else {
            out.push(ts[i].clone());
            i += 1;
        }
    }
    out
}

fn known(name: &str, t: &T) -> Result<(), Problem> {
    if FEATURES.contains(&name) && name != "inline-size" {
        return Ok(());
    }
    let hint = match name {
        "inline-size" | "block-size" => {
            Some("`inline-size` is a feature of `@container`; `@media` has `width`".to_owned())
        }
        "device-width" | "device-height" => {
            Some("the surface's `width` and `height` are what a layout gets".to_owned())
        }
        _ => did_you_mean(name, FEATURES),
    };
    Err(t
        .problem(format!("unknown media feature `{name}`"))
        .maybe_help(hint))
}

fn boolean(name: &str, t: &T) -> Result<MediaQuery, Problem> {
    known(name, t)?;
    match name {
        "prefers-reduced-motion" => Ok(feature(MediaFeature::ReducedMotion(true))),
        "prefers-contrast" => Ok(MediaQuery::Any(vec![
            feature(MediaFeature::Contrast(Contrast::More)),
            feature(MediaFeature::Contrast(Contrast::Less)),
        ])),
        "prefers-reduced-transparency" => Ok(feature(MediaFeature::ReducedTransparency(true))),
        "prefers-color-scheme" | "orientation" | "width" | "height" | "aspect-ratio" => {
            Ok(MediaQuery::All(Vec::new()))
        }
        // A screen has a resolution: `(resolution)` is `(resolution > 0)`.
        "resolution" => Ok(MediaQuery::Not(Box::new(feature(
            MediaFeature::MaxResolution(0.0),
        )))),
        // `(hover)`: the pointer hovers; `(pointer)`: there is a pointer.
        "hover" => Ok(feature(MediaFeature::Hover(Hover::Hover))),
        "any-hover" => Ok(feature(MediaFeature::AnyHover(Hover::Hover))),
        "pointer" => Ok(MediaQuery::Not(Box::new(feature(MediaFeature::Pointer(
            Pointer::None,
        ))))),
        "any-pointer" => Ok(MediaQuery::Not(Box::new(feature(
            MediaFeature::AnyPointer(Pointer::None),
        )))),
        _ => Err(t.problem(format!("`{name}` needs a value"))),
    }
}

fn plain(name: &str, name_t: &T, v: &T) -> Result<MediaQuery, Problem> {
    known(name, name_t)?;
    let word = || v.ident().ok_or_else(|| v.problem("expected a keyword"));
    let bad = |w: &str, allowed: &[&str]| {
        v.problem(format!("`{w}` is not a value of `{name}`"))
            .maybe_help(did_you_mean(w, allowed.iter().copied()))
    };
    Ok(match name {
        "prefers-color-scheme" => {
            let w = word()?;
            feature(MediaFeature::ColorScheme(
                ColorScheme::from_name(w).ok_or_else(|| bad(w, &["light", "dark"]))?,
            ))
        }
        "prefers-contrast" => {
            let w = word()?;
            if w == "custom" {
                return Err(v.problem("`custom` contrast isn't supported yet"));
            }
            feature(MediaFeature::Contrast(
                Contrast::from_name(w).ok_or_else(|| bad(w, &["no-preference", "more", "less"]))?,
            ))
        }
        "prefers-reduced-motion" => match word()? {
            "reduce" => feature(MediaFeature::ReducedMotion(true)),
            "no-preference" => feature(MediaFeature::ReducedMotion(false)),
            w => return Err(bad(w, &["reduce", "no-preference"])),
        },
        "prefers-reduced-transparency" => match word()? {
            "reduce" => feature(MediaFeature::ReducedTransparency(true)),
            "no-preference" => feature(MediaFeature::ReducedTransparency(false)),
            w => return Err(bad(w, &["reduce", "no-preference"])),
        },
        "min-width" | "min-height" | "min-aspect-ratio" | "min-resolution" => {
            range_is(&name[4..], ">=", v)?
        }
        "max-width" | "max-height" | "max-aspect-ratio" | "max-resolution" => {
            range_is(&name[4..], "<=", v)?
        }
        // An exact value, as CSS: `(aspect-ratio: 16/9)`.
        "width" | "height" | "aspect-ratio" | "resolution" => range_is(name, "=", v)?,
        "orientation" => {
            let w = word()?;
            feature(MediaFeature::Orientation(
                Orientation::from_name(w).ok_or_else(|| bad(w, &["portrait", "landscape"]))?,
            ))
        }
        "hover" | "any-hover" => {
            let w = word()?;
            let h = Hover::from_name(w).ok_or_else(|| bad(w, &["none", "hover"]))?;
            feature(if name == "hover" {
                MediaFeature::Hover(h)
            } else {
                MediaFeature::AnyHover(h)
            })
        }
        "pointer" | "any-pointer" => {
            let w = word()?;
            let p = Pointer::from_name(w).ok_or_else(|| bad(w, &["none", "coarse", "fine"]))?;
            feature(if name == "pointer" {
                MediaFeature::Pointer(p)
            } else {
                MediaFeature::AnyPointer(p)
            })
        }
        "platform" => {
            let w = word()?;
            feature(MediaFeature::Platform(Platform::from_name(w).ok_or_else(
                || bad(w, &["ios", "android", "web", "macos", "windows", "linux"]),
            )?))
        }
        _ => unreachable!("known feature"),
    })
}

/// `<`, `<=`, `>`, `>=`, `=` from one or two delimiters at `i`; the index after it.
fn comparison(ts: &[T], i: usize) -> Result<(&'static str, usize), Problem> {
    let t = ts
        .get(i)
        .ok_or_else(|| Problem::new(0, 1, "expected a comparison"))?;
    let first = match t.tok {
        Tok::Delim(c @ ('<' | '>' | '=')) => c,
        _ => return Err(t.problem("expected `<`, `<=`, `>`, `>=` or `=`")),
    };
    let eq =
        matches!(ts.get(i + 1).map(|t| &t.tok), Some(Tok::Delim('='))) && ts[i + 1].at == t.at + 1;
    Ok(match (first, eq) {
        ('<', true) => ("<=", i + 2),
        ('<', false) => ("<", i + 1),
        ('>', true) => (">=", i + 2),
        ('>', false) => (">", i + 1),
        _ => ("=", i + 1),
    })
}

/// `<name> <op> v` as a condition, of a range feature.
fn range_is(name: &str, op: &str, v: &T) -> Result<MediaQuery, Problem> {
    let (min, max) = match name {
        "width" => {
            let l = width_len(v)?;
            (MediaFeature::MinWidth(l), MediaFeature::MaxWidth(l))
        }
        "height" => {
            let l = width_len(v)?;
            (MediaFeature::MinHeight(l), MediaFeature::MaxHeight(l))
        }
        "resolution" => {
            let r = dppx(v)?;
            (MediaFeature::MinResolution(r), MediaFeature::MaxResolution(r))
        }
        _ => {
            let r = match v.tok {
                Tok::Number(n) if n > 0.0 && n.is_finite() => n,
                _ => {
                    return Err(v
                        .problem("an aspect ratio is a positive ratio: `16/9`, `1`")
                        .help("width divided by height, as `16/9`"));
                }
            };
            (
                MediaFeature::MinAspectRatio(r),
                MediaFeature::MaxAspectRatio(r),
            )
        }
    };
    Ok(compare(op, feature(min), feature(max)))
}

/// A `<resolution>` in `dppx`: `2dppx`, `2x`, `192dpi`, `75.6dpcm`, or `infinite`.
fn dppx(v: &T) -> Result<f32, Problem> {
    let help = "a resolution is `dppx` (or `x`), `dpi` or `dpcm`: `2dppx`, `2x`, `192dpi`";
    let r = match &v.tok {
        Tok::Dim(n, unit) => match unit.to_ascii_lowercase().as_str() {
            "dppx" | "x" => *n,
            "dpi" => n / 96.0,
            "dpcm" => n * 2.54 / 96.0,
            _ => {
                return Err(v
                    .problem(format!("`{unit}` is not a resolution unit"))
                    .maybe_help(did_you_mean(unit, ["dppx", "x", "dpi", "dpcm"])));
            }
        },
        Tok::Ident(w) if w.eq_ignore_ascii_case("infinite") => f32::INFINITY,
        _ => return Err(v.problem("expected a resolution").help(help)),
    };
    if r.is_nan() || r < 0.0 {
        return Err(v.problem("a resolution is not negative").help(help));
    }
    Ok(r)
}

/// A comparison from the `min-` and `max-` features of its value.
fn compare(op: &str, min: MediaQuery, max: MediaQuery) -> MediaQuery {
    match op {
        ">=" => min,
        "<=" => max,
        ">" => MediaQuery::Not(Box::new(max)),
        "<" => MediaQuery::Not(Box::new(min)),
        _ => MediaQuery::All(vec![min, max]),
    }
}

fn flip(op: &str) -> &'static str {
    match op {
        "<" => ">",
        "<=" => ">=",
        ">" => "<",
        ">=" => "<=",
        _ => "=",
    }
}

fn range_from_name(ts: &[T], whole: &T) -> Result<MediaQuery, Problem> {
    let name = ts[0].ident().unwrap_or("");
    if !RANGES.contains(&name) {
        known(name, &ts[0])?;
        return Err(ts[0]
            .problem(format!("`{name}` can't be compared"))
            .help("`width`, `height`, `aspect-ratio` and `resolution` are ranges"));
    }
    let (op, i) = comparison(ts, 1)?;
    let v = ts
        .get(i)
        .ok_or_else(|| whole.problem("a comparison needs a value"))?;
    if i + 1 != ts.len() {
        return Err(ts[i + 1].problem("unexpected text"));
    }
    range_is(name, op, v)
}

fn range_from_value(ts: &[T], whole: &T) -> Result<MediaQuery, Problem> {
    let (op1, i) = comparison(ts, 1)?;
    let name = ts
        .get(i)
        .and_then(T::ident)
        .ok_or_else(|| whole.problem("expected `width`, `height`, `aspect-ratio` or `resolution`"))?;
    if !RANGES.contains(&name) {
        return Err(ts[i].problem("`width`, `height`, `aspect-ratio` and `resolution` are ranges"));
    }
    let first = range_is(name, flip(op1), &ts[0])?;
    if i + 1 == ts.len() {
        return Ok(first);
    }
    let (op2, j) = comparison(ts, i + 1)?;
    let hi = ts
        .get(j)
        .ok_or_else(|| whole.problem("a comparison needs a value"))?;
    Ok(MediaQuery::All(vec![first, range_is(name, op2, hi)?]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolution_in_dppx() {
        let answered = |text: &str| parse_noting(text, &mut Vec::new(), true).unwrap();
        let min = |r: f32| feature(MediaFeature::MinResolution(r));
        let max = |r: f32| feature(MediaFeature::MaxResolution(r));
        assert_eq!(answered("(min-resolution: 2dppx)"), min(2.0));
        assert_eq!(answered("(min-resolution: 2DPPX)"), min(2.0));
        assert_eq!(answered("(min-resolution: 2x)"), min(2.0));
        assert_eq!(answered("(min-resolution: 192dpi)"), min(2.0));
        assert_eq!(answered("(max-resolution: 1dppx)"), max(1.0));
        assert_eq!(answered("(resolution >= 3x)"), min(3.0));
        assert_eq!(answered("(resolution < 2x)"), MediaQuery::Not(Box::new(min(2.0))));
        assert_eq!(answered("(2x <= resolution)"), min(2.0));
        assert_eq!(answered("(resolution: infinite)"), MediaQuery::All(vec![min(f32::INFINITY), max(f32::INFINITY)]));
        assert_eq!(answered("(resolution: INFINITE)"), MediaQuery::All(vec![min(f32::INFINITY), max(f32::INFINITY)]));
        assert_eq!(answered("(resolution)"), MediaQuery::Not(Box::new(max(0.0))));
        let dpcm = answered("(min-resolution: 75.6dpcm)");
        let MediaQuery::Feature(Ext::Known(MediaFeature::MinResolution(r))) = dpcm else { panic!("{dpcm:?}") };
        assert!((r - 2.0).abs() < 1e-3, "{r}");

        let bad = |text: &str| parse_noting(text, &mut Vec::new(), true).unwrap_err().message;
        assert_eq!(bad("(min-resolution: 2px)"), "`px` is not a resolution unit");
        assert_eq!(bad("(min-resolution: 2)"), "expected a resolution");
        assert_eq!(bad("(min-resolution: -1x)"), "a resolution is not negative");

        // An engine without the device pixel ratio (`@nucss/nitro-ui`): the query is false, with a note at the word.
        let mut notes = Vec::new();
        let text = "(min-resolution: 2dppx), (orientation: portrait)";
        let q = parse_noting(text, &mut notes, false).unwrap();
        assert_eq!(q, MediaQuery::Any(vec![never(), feature(MediaFeature::Orientation(Orientation::Portrait))]));
        assert_eq!(notes.len(), 1);
        assert_eq!(notes[0].message, "nucss has no answer to the media feature `min-resolution`: this query is false here");
        assert_eq!(&text[notes[0].offset..notes[0].offset + notes[0].len], "min-resolution");
    }

    #[test]
    fn features_and_logic() {
        assert_eq!(
            parse("(prefers-color-scheme: dark)").unwrap(),
            feature(MediaFeature::ColorScheme(ColorScheme::Dark))
        );
        assert_eq!(
            parse("screen and (min-width: 600px)").unwrap(),
            feature(MediaFeature::MinWidth(Length::px(600.0)))
        );
        assert_eq!(
            parse("(width >= 40rem)").unwrap(),
            feature(MediaFeature::MinWidth(Length::rem(40.0)))
        );
        assert_eq!(
            parse("(400px <= width < 900px)").unwrap(),
            MediaQuery::All(vec![
                feature(MediaFeature::MinWidth(Length::px(400.0))),
                MediaQuery::Not(Box::new(feature(MediaFeature::MinWidth(Length::px(900.0))))),
            ])
        );
        assert_eq!(
            parse("(platform: ios), (platform: android)").unwrap(),
            MediaQuery::Any(vec![
                feature(MediaFeature::Platform(Platform::Ios)),
                feature(MediaFeature::Platform(Platform::Android)),
            ])
        );
        assert_eq!(
            parse("not ((prefers-reduced-motion) or (prefers-contrast: more))").unwrap(),
            MediaQuery::Not(Box::new(MediaQuery::Any(vec![
                feature(MediaFeature::ReducedMotion(true)),
                feature(MediaFeature::Contrast(Contrast::More)),
            ])))
        );
        assert_eq!(parse("print").unwrap(), never());
    }

    #[test]
    fn the_s8_features() {
        assert_eq!(
            parse("(orientation: landscape)").unwrap(),
            feature(MediaFeature::Orientation(Orientation::Landscape))
        );
        assert_eq!(
            parse("(aspect-ratio >= 16/9)").unwrap(),
            feature(MediaFeature::MinAspectRatio(16.0 / 9.0))
        );
        assert_eq!(
            parse("(min-height: 600px)").unwrap(),
            feature(MediaFeature::MinHeight(Length::px(600.0)))
        );
        assert_eq!(
            parse("(500px < height <= 900px)").unwrap(),
            MediaQuery::All(vec![
                MediaQuery::Not(Box::new(feature(MediaFeature::MaxHeight(Length::px(
                    500.0
                ))))),
                feature(MediaFeature::MaxHeight(Length::px(900.0))),
            ])
        );
        assert_eq!(
            parse("(any-hover: hover) and (pointer: fine)").unwrap(),
            MediaQuery::All(vec![
                feature(MediaFeature::AnyHover(Hover::Hover)),
                feature(MediaFeature::Pointer(Pointer::Fine)),
            ])
        );
        assert_eq!(
            parse("(pointer)").unwrap(),
            MediaQuery::Not(Box::new(feature(MediaFeature::Pointer(Pointer::None))))
        );
        assert_eq!(
            parse("(prefers-reduced-transparency)").unwrap(),
            feature(MediaFeature::ReducedTransparency(true))
        );
        assert_eq!(
            parse("(width: 600px)").unwrap(),
            MediaQuery::All(vec![
                feature(MediaFeature::MinWidth(Length::px(600.0))),
                feature(MediaFeature::MaxWidth(Length::px(600.0))),
            ])
        );
    }

    #[test]
    fn mistakes() {
        assert_eq!(
            parse("(inline-size > 300px)").unwrap_err().help.unwrap(),
            "`inline-size` is a feature of `@container`; `@media` has `width`"
        );
        assert!(parse("(aspect-ratio > 0/1)").is_err());
        assert!(
            parse("(hover: maybe)")
                .unwrap_err()
                .message
                .contains("not a value of `hover`")
        );
        assert_eq!(
            parse("(platform: ois)").unwrap_err().help.unwrap(),
            "did you mean `ios`?"
        );
        assert_eq!(
            parse("(prefers-color-schem: dark)")
                .unwrap_err()
                .help
                .unwrap(),
            "did you mean `prefers-color-scheme`?"
        );
    }
}
