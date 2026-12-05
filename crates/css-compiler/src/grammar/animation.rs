//! The grammar of motion: `animation` and its longhands,
//! `animation-range`, scroll and view timelines, `timeline-scope`, `view-transition-name`.
//! As CSS Animations 1 and 2 and Scroll-driven Animations 1; `@keyframes` blocks are the
//! compiler's (`compile.rs`).

use css_schema::{
    AnimationDirection, AnimationTimeline, Composition, Easing, FillMode, LengthPercentage,
    PlayState, RangeEdge, RangeName, Scroller, Style, StyleProp, TimelineAxis, TimelineScope,
};

use crate::grammar::Problem;
use crate::grammar::value::{self, T, Tok};
use crate::suggest::did_you_mean;

fn commas(ts: &[T]) -> Vec<&[T]> {
    ts.split(|t| t.tok == Tok::Comma).collect()
}

fn whole(ts: &[T], msg: impl Into<String>) -> Problem {
    match (ts.first(), ts.last()) {
        (Some(a), Some(b)) => Problem::new(a.at, (b.at + b.len).saturating_sub(a.at), msg),
        _ => Problem::new(0, 1, msg),
    }
}

fn one<'a>(ts: &'a [T], what: &str) -> Result<&'a T, Problem> {
    match ts {
        [t] => Ok(t),
        [] => Err(Problem::new(0, 1, format!("`{what}` needs a value"))),
        [_, extra, ..] => Err(extra.problem(format!("`{what}` takes one value per item"))),
    }
}

/// A plain length or percentage: a `calc()` isn't taken in a range or an inset.
fn lp(t: &T, what: &str) -> Result<LengthPercentage, Problem> {
    match value::length_percentage(t)? {
        Ok(v) => Ok(v),
        Err(_) => Err(t.problem(format!(
            "{what} takes a length or a percentage, not `calc()`"
        ))),
    }
}

/// `none` or a `<dashed-ident>` (a timeline's name).
fn dashed_or_none(t: &T, what: &str) -> Result<Option<String>, Problem> {
    match t.ident() {
        Some("none") => Ok(None),
        Some(n) if css_schema::motion::is_dashed(n) => Ok(Some(n.to_owned())),
        _ => Err(t
            .problem(format!(
                "`{what}` takes `none` or a name that starts with `--`"
            ))
            .help("timelines are named like custom properties: `--page`")),
    }
}

fn axis(t: &T) -> Option<TimelineAxis> {
    t.ident().and_then(TimelineAxis::from_name)
}

/// A keyframes name: a `<custom-ident>` (not a CSS-wide keyword, not `none`) or a string.
fn name(t: &T) -> Result<Option<String>, Problem> {
    match &t.tok {
        Tok::Ident(i) if i == "none" => Ok(None),
        Tok::Ident(i)
            if matches!(
                i.as_str(),
                "initial" | "inherit" | "unset" | "default" | "revert" | "revert-layer"
            ) =>
        {
            Err(t.problem(format!("`{i}` can't name an animation")))
        }
        Tok::Ident(i) => Ok(Some(i.clone())),
        Tok::Str(s) if !s.is_empty() => Ok(Some(s.clone())),
        _ => Err(t.problem("an animation is named by an identifier: `animation-name: pop`")),
    }
}

fn iterations(t: &T) -> Result<f32, Problem> {
    match &t.tok {
        Tok::Ident(i) if i == "infinite" => Ok(-1.0),
        Tok::Number(n) if *n >= 0.0 && n.is_finite() => Ok(*n),
        _ => Err(t.problem("`animation-iteration-count` takes a number from 0 or `infinite`")),
    }
}

fn duration(t: &T) -> Result<f32, Problem> {
    if t.ident() == Some("auto") {
        return Ok(0.0);
    }
    let ms = value::time(t)?;
    if ms < 0.0 {
        return Err(t.problem("a duration can't be negative"));
    }
    Ok(ms)
}

fn keyword<K>(t: &T, prop: &str, from: fn(&str) -> Option<K>, all: &[&str]) -> Result<K, Problem> {
    let Some(i) = t.ident() else {
        return Err(t.problem(format!("`{prop}` takes a keyword")));
    };
    from(i).ok_or_else(|| {
        t.problem(format!("`{i}` is not a value of `{prop}`"))
            .maybe_help(did_you_mean(i, all.iter().copied()))
    })
}

/// An item of `animation-timeline`.
fn timeline(t: &T) -> Result<AnimationTimeline, Problem> {
    match &t.tok {
        Tok::Ident(i) if i == "auto" => Ok(AnimationTimeline::Auto),
        Tok::Ident(i) if i == "none" => Ok(AnimationTimeline::None),
        Tok::Ident(i) if css_schema::motion::is_dashed(i) => Ok(AnimationTimeline::Named(i.clone())),
        Tok::Func(f, args) if f == "scroll" => {
            let (mut scroller, mut ax) = (None, None);
            for a in args.iter().flatten() {
                if let Some(s) = a.ident().and_then(Scroller::from_name)
                    && scroller.is_none()
                {
                    scroller = Some(s);
                } else if let Some(x) = axis(a)
                    && ax.is_none()
                {
                    ax = Some(x);
                } else {
                    return Err(a.problem(
                        "`scroll()` takes a scroller (`nearest`, `root`, `self`) and an axis \
                         (`block`, `inline`, `x`, `y`)",
                    ));
                }
            }
            if args.len() > 1 {
                return Err(t.problem("`scroll()` takes its values without commas"));
            }
            Ok(AnimationTimeline::ScrollProgress(
                scroller.unwrap_or(Scroller::Nearest),
                ax.unwrap_or(TimelineAxis::Block),
            ))
        }
        Tok::Func(f, args) if f == "view" => {
            if args.len() > 1 {
                return Err(t.problem("`view()` takes its values without commas"));
            }
            let (mut ax, mut insets) = (None, Vec::new());
            for a in args.iter().flatten() {
                if let Some(x) = axis(a)
                    && ax.is_none()
                    && insets.is_empty()
                {
                    ax = Some(x);
                } else if a.ident() == Some("auto") {
                    insets.push(None);
                } else {
                    insets.push(Some(lp(a, "the inset of `view()`")?));
                }
            }
            if insets.len() > 2 {
                return Err(t.problem("`view()` takes at most two insets"));
            }
            let start = insets.first().copied().flatten();
            let end = match insets.get(1) {
                Some(i) => *i,
                None => start,
            };
            Ok(AnimationTimeline::ViewProgress(ax.unwrap_or(TimelineAxis::Block), start, end))
        }
        Tok::Ident(i) => Err(t
            .problem(format!("`{i}` is not a timeline"))
            .help("a named timeline starts with `--`: `animation-timeline: --page`; or `auto`, `none`, `scroll()`, `view()`")),
        _ => Err(t.problem("`animation-timeline` takes `auto`, `none`, a `--name`, `scroll()` or `view()`")),
    }
}

/// One end of `animation-range`: `normal`, an offset, or a range name with an optional offset.
fn edge(ts: &[T]) -> Result<RangeEdge, Problem> {
    match ts {
        [t] if t.ident() == Some("normal") => Ok(RangeEdge::Normal),
        [t] => match t.ident().and_then(RangeName::from_name) {
            Some(n) => Ok(RangeEdge::Named(n, None)),
            None => Ok(RangeEdge::Offset(lp(t, "`animation-range`")?)),
        },
        [n, o] => match n.ident().and_then(RangeName::from_name) {
            Some(name) => Ok(RangeEdge::Named(name, Some(lp(o, "`animation-range`")?))),
            None => Err(n.problem(
                "a range is `normal`, an offset, or a name (`cover`, `contain`, `entry`, `exit`, \
                 `entry-crossing`, `exit-crossing`) and an offset",
            )),
        },
        _ => Err(whole(
            ts,
            "a range end is `normal`, an offset, or a name and an offset",
        )),
    }
}

/// The longhands of motion (`StyleKind::Motion`).
pub(crate) fn longhand(p: StyleProp, ts: &[T]) -> Result<Style, Problem> {
    use StyleProp as P;
    let n = p.name().unwrap_or("?");
    let list = |f: &dyn Fn(&T) -> Result<f32, Problem>| -> Result<Vec<f32>, Problem> {
        commas(ts)
            .into_iter()
            .map(|part| f(one(part, n)?))
            .collect()
    };
    Ok(match p {
        P::Frame => {
            return Err(whole(
                ts,
                "`-nuc-frame` is a transition target, not a property: `transition: -nuc-frame 300ms`",
            ));
        }
        P::AnimationName => Style::AnimationName(
            commas(ts)
                .into_iter()
                .map(|part| name(one(part, n)?))
                .collect::<Result<_, _>>()?,
        ),
        P::AnimationDuration => Style::AnimationDuration(list(&duration)?),
        P::AnimationDelay => Style::AnimationDelay(list(&value::time)?),
        P::AnimationIterationCount => Style::AnimationIterationCount(list(&iterations)?),
        P::AnimationDirection => Style::AnimationDirection(
            commas(ts)
                .into_iter()
                .map(|part| {
                    keyword(
                        one(part, n)?,
                        n,
                        AnimationDirection::from_name,
                        &["normal", "reverse", "alternate", "alternate-reverse"],
                    )
                })
                .collect::<Result<_, _>>()?,
        ),
        P::AnimationFillMode => Style::AnimationFillMode(
            commas(ts)
                .into_iter()
                .map(|part| {
                    keyword(
                        one(part, n)?,
                        n,
                        FillMode::from_name,
                        &["none", "forwards", "backwards", "both"],
                    )
                })
                .collect::<Result<_, _>>()?,
        ),
        P::AnimationPlayState => Style::AnimationPlayState(
            commas(ts)
                .into_iter()
                .map(|part| {
                    keyword(
                        one(part, n)?,
                        n,
                        PlayState::from_name,
                        &["running", "paused"],
                    )
                })
                .collect::<Result<_, _>>()?,
        ),
        P::AnimationComposition => Style::AnimationComposition(
            commas(ts)
                .into_iter()
                .map(|part| {
                    keyword(
                        one(part, n)?,
                        n,
                        Composition::from_name,
                        &["replace", "add", "accumulate"],
                    )
                })
                .collect::<Result<_, _>>()?,
        ),
        P::AnimationTimingFunction => Style::AnimationTimingFunction(
            commas(ts)
                .into_iter()
                .map(|part| value::easing(one(part, n)?))
                .collect::<Result<_, _>>()?,
        ),
        P::AnimationTimeline => Style::AnimationTimeline(
            commas(ts)
                .into_iter()
                .map(|part| timeline(one(part, n)?))
                .collect::<Result<_, _>>()?,
        ),
        P::AnimationRangeStart | P::AnimationRangeEnd => {
            let v = commas(ts).into_iter().map(edge).collect::<Result<_, _>>()?;
            if p == P::AnimationRangeStart {
                Style::AnimationRangeStart(v)
            } else {
                Style::AnimationRangeEnd(v)
            }
        }
        P::ScrollTimelineName | P::ViewTimelineName => {
            let v = commas(ts)
                .into_iter()
                .map(|part| dashed_or_none(one(part, n)?, n))
                .collect::<Result<_, _>>()?;
            if p == P::ScrollTimelineName {
                Style::ScrollTimelineName(v)
            } else {
                Style::ViewTimelineName(v)
            }
        }
        P::ScrollTimelineAxis | P::ViewTimelineAxis => {
            let v = commas(ts)
                .into_iter()
                .map(|part| {
                    keyword(
                        one(part, n)?,
                        n,
                        TimelineAxis::from_name,
                        &["block", "inline", "x", "y"],
                    )
                })
                .collect::<Result<_, _>>()?;
            if p == P::ScrollTimelineAxis {
                Style::ScrollTimelineAxis(v)
            } else {
                Style::ViewTimelineAxis(v)
            }
        }
        P::ViewTimelineInset => Style::ViewTimelineInset(
            commas(ts)
                .into_iter()
                .map(insets)
                .collect::<Result<_, _>>()?,
        ),
        P::TimelineScope => Style::TimelineScope(scope(ts)?),
        P::ViewTransitionName => Style::ViewTransitionName(match one(ts, n)?.ident() {
            Some("none") => None,
            Some("auto" | "match-element") => {
                return Err(ts[0].problem(
                    "`view-transition-name` takes `none` or a name in this version: shared \
                     elements are named by the author",
                ));
            }
            Some(i) => Some(i.to_owned()),
            None => return Err(ts[0].problem("`view-transition-name` takes `none` or a name")),
        }),
        _ => return Err(whole(ts, format!("`{n}` is not supported"))),
    })
}

/// One item of `view-timeline-inset`: one or two of `auto` or a length or percentage.
fn insets(ts: &[T]) -> Result<(Option<LengthPercentage>, Option<LengthPercentage>), Problem> {
    let side = |t: &T| -> Result<Option<LengthPercentage>, Problem> {
        if t.ident() == Some("auto") {
            Ok(None)
        } else {
            lp(t, "`view-timeline-inset`").map(Some)
        }
    };
    match ts {
        [a] => {
            let a = side(a)?;
            Ok((a, a))
        }
        [a, b] => Ok((side(a)?, side(b)?)),
        _ => Err(whole(
            ts,
            "`view-timeline-inset` takes one or two insets per timeline",
        )),
    }
}

fn scope(ts: &[T]) -> Result<TimelineScope, Problem> {
    match ts {
        [t] if t.ident() == Some("none") => return Ok(TimelineScope::None),
        [t] if t.ident() == Some("all") => return Ok(TimelineScope::All),
        _ => {}
    }
    let mut names = Vec::new();
    for part in commas(ts) {
        match dashed_or_none(one(part, "timeline-scope")?, "timeline-scope")? {
            Some(n) => names.push(n),
            None => return Err(part[0].problem("`none` stands alone in `timeline-scope`")),
        }
    }
    Ok(TimelineScope::Names(names))
}

/// The longhands `animation` sets, in order: it resets `animation-timeline` and
/// `animation-range` too (Scroll-driven Animations 1).
pub(crate) const ANIMATION: [StyleProp; 11] = [
    StyleProp::AnimationName,
    StyleProp::AnimationDuration,
    StyleProp::AnimationTimingFunction,
    StyleProp::AnimationDelay,
    StyleProp::AnimationIterationCount,
    StyleProp::AnimationDirection,
    StyleProp::AnimationFillMode,
    StyleProp::AnimationPlayState,
    StyleProp::AnimationTimeline,
    StyleProp::AnimationRangeStart,
    StyleProp::AnimationRangeEnd,
];

/// `animation: <duration> || <easing> || <delay> || <iterations> || <direction> || <fill> ||
/// <play-state> || <name>, …` (CSS Animations 1 §3.10): a keyword is read as what it can be
/// first, the name is what is left; the first time is the duration, the second the delay.
pub(crate) fn animation(ts: &[T]) -> Result<Vec<Style>, Problem> {
    let (mut names, mut durations, mut easings, mut delays) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let (mut counts, mut directions, mut fills, mut states) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let items = commas(ts);
    for item in &items {
        let (mut nm, mut times, mut easing) = (None::<Option<String>>, Vec::new(), None);
        let (mut count, mut direction, mut fill, mut state) = (None, None, None, None);
        for t in *item {
            if let Ok(ms) = value::time(t) {
                if times.len() == 2 {
                    return Err(t.problem("an animation has a duration and a delay"));
                }
                times.push(ms);
                continue;
            }
            let id = t.ident();
            if value::is_easing_function(t) {
                if easing.is_some() {
                    return Err(t.problem("an animation has one easing"));
                }
                easing = Some(value::easing(t)?);
                continue;
            }
            if easing.is_none()
                && !matches!(t.tok, Tok::Ident(_) if id.is_some_and(|i| AnimationDirection::from_name(i).is_some() || FillMode::from_name(i).is_some() || PlayState::from_name(i).is_some() || i == "infinite"))
                && let Ok(e) = value::easing(t)
            {
                easing = Some(e);
                continue;
            }
            if count.is_none() && (matches!(t.tok, Tok::Number(_)) || id == Some("infinite")) {
                count = Some(iterations(t)?);
                continue;
            }
            if let Some(d) = id.and_then(AnimationDirection::from_name)
                && direction.is_none()
            {
                direction = Some(d);
                continue;
            }
            if let Some(f) = id.and_then(FillMode::from_name)
                && fill.is_none()
                && id != Some("none")
            {
                fill = Some(f);
                continue;
            }
            if let Some(s) = id.and_then(PlayState::from_name)
                && state.is_none()
            {
                state = Some(s);
                continue;
            }
            if nm.is_some() {
                return Err(t.problem("an animation has one name"));
            }
            nm = Some(name(t)?);
        }
        if times.first().is_some_and(|d| *d < 0.0) {
            return Err(whole(item, "a duration can't be negative"));
        }
        names.push(nm.flatten());
        durations.push(times.first().copied().unwrap_or(0.0));
        delays.push(times.get(1).copied().unwrap_or(0.0));
        easings.push(easing.unwrap_or(Easing::Ease));
        counts.push(count.unwrap_or(1.0));
        directions.push(direction.unwrap_or(AnimationDirection::Normal));
        fills.push(fill.unwrap_or(FillMode::None));
        states.push(state.unwrap_or(PlayState::Running));
    }
    let n = items.len();
    Ok(vec![
        Style::AnimationName(names),
        Style::AnimationDuration(durations),
        Style::AnimationTimingFunction(easings),
        Style::AnimationDelay(delays),
        Style::AnimationIterationCount(counts),
        Style::AnimationDirection(directions),
        Style::AnimationFillMode(fills),
        Style::AnimationPlayState(states),
        Style::AnimationTimeline(vec![AnimationTimeline::Auto; n]),
        Style::AnimationRangeStart(vec![RangeEdge::Normal; n]),
        Style::AnimationRangeEnd(vec![RangeEdge::Normal; n]),
    ])
}

/// `animation-range: <start> <end>?, …`: a range name alone is that range from 0% to 100%.
pub(crate) fn range(ts: &[T]) -> Result<Vec<Style>, Problem> {
    let (mut starts, mut ends) = (Vec::new(), Vec::new());
    for item in commas(ts) {
        // Split into the start and the end: a name may take an offset after it.
        let (start, end): (&[T], &[T]) = match item {
            [] => return Err(Problem::new(0, 1, "`animation-range` needs a value")),
            [_] => (item, &[]),
            [a, b]
                if a.ident().and_then(RangeName::from_name).is_some()
                    && b.ident().and_then(RangeName::from_name).is_none() =>
            {
                (item, &[])
            }
            [a, _] if a.ident().and_then(RangeName::from_name).is_none() => {
                (&item[..1], &item[1..])
            }
            [_, _] => (&item[..1], &item[1..]),
            [a, ..] if a.ident().and_then(RangeName::from_name).is_some() => {
                (&item[..2], &item[2..])
            }
            _ => (&item[..1], &item[1..]),
        };
        let s = edge(start)?;
        let e = if end.is_empty() {
            match &s {
                // `entry` alone is `entry 0% entry 100%`.
                RangeEdge::Named(n, None) => {
                    RangeEdge::Named(*n, Some(LengthPercentage::Percent(100.0)))
                }
                _ => RangeEdge::Normal,
            }
        } else {
            edge(end)?
        };
        starts.push(s);
        ends.push(e);
    }
    Ok(vec![
        Style::AnimationRangeStart(starts),
        Style::AnimationRangeEnd(ends),
    ])
}

/// `scroll-timeline: [<name> <axis>?]#` and `view-timeline: [<name> [<axis> || <inset>]?]#`.
pub(crate) fn timelines(view: bool, ts: &[T]) -> Result<Vec<Style>, Problem> {
    let what = if view {
        "view-timeline"
    } else {
        "scroll-timeline"
    };
    let (mut names, mut axes, mut insetss) = (Vec::new(), Vec::new(), Vec::new());
    for item in commas(ts) {
        let Some((first, rest)) = item.split_first() else {
            return Err(Problem::new(0, 1, format!("`{what}` needs a value")));
        };
        names.push(dashed_or_none(first, what)?);
        let mut ax = None;
        let mut inset = Vec::new();
        for t in rest {
            if let Some(a) = axis(t)
                && ax.is_none()
            {
                ax = Some(a);
            } else if view {
                inset.push(t.clone());
            } else {
                return Err(t.problem("`scroll-timeline` takes a name and an axis"));
            }
        }
        axes.push(ax.unwrap_or(TimelineAxis::Block));
        if view {
            insetss.push(if inset.is_empty() {
                (None, None)
            } else {
                insets(&inset)?
            });
        }
    }
    Ok(if view {
        vec![
            Style::ViewTimelineName(names),
            Style::ViewTimelineAxis(axes),
            Style::ViewTimelineInset(insetss),
        ]
    } else {
        vec![
            Style::ScrollTimelineName(names),
            Style::ScrollTimelineAxis(axes),
        ]
    })
}

#[cfg(all(test, feature = "compiler"))]
mod tests {
    use css_schema::{LengthPercentage as LP, StepPosition};

    use super::*;
    use crate::grammar::props::{declaration, lookup};
    use crate::grammar::value::tokens;

    fn decl(name: &str, value: &str) -> Result<Vec<Style>, Problem> {
        declaration(lookup(name)?, &tokens(value).unwrap())
    }

    fn get(styles: &[Style], p: StyleProp) -> Style {
        styles.iter().find(|s| s.prop() == p).cloned().unwrap()
    }

    #[test]
    fn the_shorthand_reads_its_parts_in_any_order() {
        let s = decl("animation", "pop 450ms -nuc-spring(0.5)").unwrap();
        assert_eq!(s.len(), ANIMATION.len());
        assert_eq!(
            get(&s, StyleProp::AnimationName),
            Style::AnimationName(vec![Some("pop".into())])
        );
        assert_eq!(
            get(&s, StyleProp::AnimationDuration),
            Style::AnimationDuration(vec![450.0])
        );
        assert_eq!(
            get(&s, StyleProp::AnimationTimingFunction),
            Style::AnimationTimingFunction(vec![Easing::Spring(0.5)])
        );
        assert_eq!(
            get(&s, StyleProp::AnimationTimeline),
            Style::AnimationTimeline(vec![AnimationTimeline::Auto])
        );
        let s = decl(
            "animation",
            "turn 1s steps(12) infinite, by 2.3s 100ms linear alternate both paused",
        )
        .unwrap();
        assert_eq!(
            get(&s, StyleProp::AnimationIterationCount),
            Style::AnimationIterationCount(vec![-1.0, 1.0])
        );
        assert_eq!(
            get(&s, StyleProp::AnimationTimingFunction),
            Style::AnimationTimingFunction(vec![
                Easing::Steps(12, StepPosition::JumpEnd),
                Easing::Linear
            ])
        );
        assert_eq!(
            get(&s, StyleProp::AnimationDelay),
            Style::AnimationDelay(vec![0.0, 100.0])
        );
        assert_eq!(
            get(&s, StyleProp::AnimationDirection),
            Style::AnimationDirection(vec![
                AnimationDirection::Normal,
                AnimationDirection::Alternate
            ])
        );
        assert_eq!(
            get(&s, StyleProp::AnimationFillMode),
            Style::AnimationFillMode(vec![FillMode::None, FillMode::Both])
        );
        assert_eq!(
            get(&s, StyleProp::AnimationPlayState),
            Style::AnimationPlayState(vec![PlayState::Running, PlayState::Paused])
        );
        // `none` is the name; an animation with two names is a mistake.
        assert_eq!(
            get(
                &decl("animation", "none").unwrap(),
                StyleProp::AnimationName
            ),
            Style::AnimationName(vec![None])
        );
        assert!(decl("animation", "pop spin 1s").is_err());
        assert!(decl("animation", "pop 1s 2s 3s").is_err());
    }

    #[test]
    fn longhands() {
        assert_eq!(
            decl("animation-name", "pop, none, \"spin\"").unwrap(),
            [Style::AnimationName(vec![
                Some("pop".into()),
                None,
                Some("spin".into())
            ])]
        );
        assert!(decl("animation-name", "inherit, pop").is_err());
        assert_eq!(
            decl("animation-iteration-count", "infinite, 2.5").unwrap(),
            [Style::AnimationIterationCount(vec![-1.0, 2.5])]
        );
        assert!(decl("animation-iteration-count", "-1").is_err());
        assert!(decl("animation-duration", "-1s").is_err());
        assert_eq!(
            decl("animation-duration", "auto").unwrap(),
            [Style::AnimationDuration(vec![0.0])]
        );
        assert!(decl("animation-direction", "alternte").is_err());
        assert_eq!(
            decl(
                "animation-timeline",
                "--page, scroll(root x), view(y 10px auto), auto"
            )
            .unwrap(),
            [Style::AnimationTimeline(vec![
                AnimationTimeline::Named("--page".into()),
                AnimationTimeline::ScrollProgress(Scroller::Root, TimelineAxis::X),
                AnimationTimeline::ViewProgress(
                    TimelineAxis::Y,
                    Some(LP::Length(css_schema::Length::px(10.0))),
                    None
                ),
                AnimationTimeline::Auto,
            ])]
        );
        assert!(decl("animation-timeline", "page").is_err());
        assert_eq!(
            decl("animation-timeline", "scroll()").unwrap(),
            [Style::AnimationTimeline(vec![
                AnimationTimeline::ScrollProgress(Scroller::Nearest, TimelineAxis::Block)
            ])]
        );
        assert!(decl("-nuc-frame", "1").is_err());
        assert_eq!(
            decl("view-transition-name", "photo-7").unwrap(),
            [Style::ViewTransitionName(Some("photo-7".into()))]
        );
        assert!(decl("view-transition-name", "auto").is_err());
        assert!(decl("view-transition-class", "card").is_err());
        assert_eq!(
            decl("animation-composition", "replace, add, accumulate").unwrap(),
            [Style::AnimationComposition(vec![
                Composition::Replace,
                Composition::Add,
                Composition::Accumulate
            ])]
        );
        assert!(decl("animation-composition", "sum").is_err());
        assert_eq!(
            decl("timeline-scope", "--sheet, --swipe").unwrap(),
            [Style::TimelineScope(TimelineScope::Names(vec![
                "--sheet".into(),
                "--swipe".into()
            ]))]
        );
        assert_eq!(
            decl("timeline-scope", "all").unwrap(),
            [Style::TimelineScope(TimelineScope::All)]
        );
        assert!(decl("timeline-scope", "sheet").is_err());
    }

    #[test]
    fn ranges_and_timelines() {
        let px = |v: f32| LP::Length(css_schema::Length::px(v));
        assert_eq!(
            decl("animation-range", "0 240px").unwrap(),
            [
                Style::AnimationRangeStart(vec![RangeEdge::Offset(px(0.0))]),
                Style::AnimationRangeEnd(vec![RangeEdge::Offset(px(240.0))]),
            ]
        );
        assert_eq!(
            decl("animation-range", "entry").unwrap(),
            [
                Style::AnimationRangeStart(vec![RangeEdge::Named(RangeName::Entry, None)]),
                Style::AnimationRangeEnd(vec![RangeEdge::Named(
                    RangeName::Entry,
                    Some(LP::Percent(100.0))
                )]),
            ]
        );
        assert_eq!(
            decl("animation-range", "entry 20% exit 80%").unwrap(),
            [
                Style::AnimationRangeStart(vec![RangeEdge::Named(
                    RangeName::Entry,
                    Some(LP::Percent(20.0))
                )]),
                Style::AnimationRangeEnd(vec![RangeEdge::Named(
                    RangeName::Exit,
                    Some(LP::Percent(80.0))
                )]),
            ]
        );
        assert_eq!(
            decl("scroll-timeline", "--page y").unwrap(),
            [
                Style::ScrollTimelineName(vec![Some("--page".into())]),
                Style::ScrollTimelineAxis(vec![TimelineAxis::Y]),
            ]
        );
        assert!(decl("scroll-timeline", "page").is_err());
        assert_eq!(
            decl("view-timeline", "--card inline 10%").unwrap(),
            [
                Style::ViewTimelineName(vec![Some("--card".into())]),
                Style::ViewTimelineAxis(vec![TimelineAxis::Inline]),
                Style::ViewTimelineInset(vec![(Some(LP::Percent(10.0)), Some(LP::Percent(10.0)))]),
            ]
        );
    }
}
