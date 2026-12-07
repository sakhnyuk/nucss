//! Transitions and keyframe animations of layout properties (`width`, `margin-top`, `gap`,
//! `flex-grow`…). No compositor animates layout: CSS means a layout at every frame, and that is
//! what happens. The engine keeps the style the node's CSS says (its target) and lays the node
//! out with a copy whose properties in motion are where their easing puts them at the frame's
//! time; the host's display link drives the frames (`schedule(1)`), and stops when the last
//! transition ends and no animation is in its iterations. Only the dirty chain is laid out
//! again: Taffy's caches keep the rest.
//!
//! A key frame's value that doesn't interpolate (`auto`, a keyword) can't be written into a
//! copy of the style: it joins the node's cascade as a declaration while the key frame shows
//! (`NodeMotion::overrides`), between the normal declarations and the `!important` ones, where
//! CSS puts animations.

use std::rc::Rc;

use css_motion::interp::{self, LAYOUT, op};
use css_motion::sample::{self, Phase};
use css_motion::{Decision, Declared};
use css_paint::StyleValue;
use css_values::{CalcExpr, Calcs};
use css_schema::{Style as Decl, StyleProp};
use taffy::{CompactLength, Dimension, LengthPercentage, LengthPercentageAuto, Style};

use crate::motion::Motion;
use crate::node::{self, Node};

/// A length of a layout style as a value transitions compare and interpolate (the forms of
/// `css_motion::interp`): a length in pt, a percentage (as Taffy holds it, a fraction), a
/// `calc()`, or `Null` for what doesn't interpolate (`auto`, a sizing keyword).
fn length(raw: CompactLength, calcs: &Calcs) -> StyleValue {
    match raw.tag() {
        CompactLength::LENGTH_TAG => interp::from_linear(raw.value(), 0.0),
        CompactLength::PERCENT_TAG => interp::from_linear(0.0, raw.value()),
        // `fit-content(calc())` is a sizing keyword with an argument: not a length.
        _ if raw.is_plain_calc() => match calcs.expr(raw.calc_value()) {
            Some(CalcExpr::Linear(pt, fraction)) => interp::from_linear(*pt, *fraction),
            Some(e) => {
                let mut out = Vec::new();
                encode(e, &mut out);
                StyleValue::Numbers(out.into())
            }
            None => StyleValue::Null,
        },
        _ => StyleValue::Null,
    }
}

/// A `calc()` expression in the prefix form of `css_motion::interp`.
fn encode(e: &CalcExpr, out: &mut Vec<f32>) {
    let list = |code: f32, items: &[CalcExpr], out: &mut Vec<f32>| {
        out.extend([code, items.len() as f32]);
        for i in items {
            encode(i, out);
        }
    };
    match e {
        CalcExpr::Linear(pt, fraction) => out.extend([op::LINEAR, *pt, *fraction]),
        CalcExpr::Scale(inner, k) => {
            out.extend([op::SCALE, *k]);
            encode(inner, out);
        }
        CalcExpr::Sum(items) => list(op::SUM, items, out),
        CalcExpr::Min(items) => list(op::MIN, items, out),
        CalcExpr::Max(items) => list(op::MAX, items, out),
        CalcExpr::Size(basis) => out.extend([op::SIZE, f32::from(basis.code())]),
    }
}

/// The expression at the start of `e` in prefix form, and what follows it. `None` for what is
/// no expression (never made here: the values come from [`encode`] and `interp::layout_mix`).
fn decode(e: &[f32]) -> Option<(CalcExpr, &[f32])> {
    let (&code, rest) = e.split_first()?;
    let list = |rest: &[f32]| -> Option<(Vec<CalcExpr>, usize)> {
        let (&n, mut rest) = rest.split_first()?;
        let total = rest.len();
        let mut items = Vec::new();
        for _ in 0..n as usize {
            let (item, after) = decode(rest)?;
            items.push(item);
            rest = after;
        }
        Some((items, 1 + total - rest.len()))
    };
    if code == op::LINEAR {
        let [pt, fraction, rest @ ..] = rest else {
            return None;
        };
        Some((CalcExpr::Linear(*pt, *fraction), rest))
    } else if code == op::SCALE {
        let (&k, rest) = rest.split_first()?;
        let (inner, rest) = decode(rest)?;
        Some((CalcExpr::Scale(Box::new(inner), k), rest))
    } else if code == op::SIZE {
        let (&basis, rest) = rest.split_first()?;
        let basis = css_schema::SizeBasis::from_code(basis as u8);
        basis.is_known().then_some((CalcExpr::Size(basis), rest))
    } else {
        let (items, used) = list(rest)?;
        let rest = &rest[used..];
        if code == op::SUM {
            Some((CalcExpr::Sum(items), rest))
        } else if code == op::MIN {
            Some((CalcExpr::Min(items), rest))
        } else if code == op::MAX {
            Some((CalcExpr::Max(items), rest))
        } else {
            None
        }
    }
}

/// A layout property of a style as Taffy holds it: what two styles are compared by, so that a
/// style change builds values only for the properties it changed.
#[derive(Clone, Copy, PartialEq)]
enum Raw {
    Number(f32),
    Length(CompactLength),
    /// Not a property laid out in flight.
    None,
}

fn raw(s: &Style, prop: StyleProp) -> Raw {
    use StyleProp as P;
    Raw::Length(match prop {
        P::FlexGrow => return Raw::Number(s.flex_grow),
        P::FlexShrink => return Raw::Number(s.flex_shrink),
        P::FlexBasis => s.flex_basis.into_raw(),
        P::RowGap => s.gap.height.into_raw(),
        P::ColumnGap => s.gap.width.into_raw(),
        P::Width => s.size.width.into_raw(),
        P::Height => s.size.height.into_raw(),
        P::MinWidth => s.min_size.width.into_raw(),
        P::MinHeight => s.min_size.height.into_raw(),
        P::MaxWidth => s.max_size.width.into_raw(),
        P::MaxHeight => s.max_size.height.into_raw(),
        P::PaddingTop => s.padding.top.into_raw(),
        P::PaddingRight => s.padding.right.into_raw(),
        P::PaddingBottom => s.padding.bottom.into_raw(),
        P::PaddingLeft => s.padding.left.into_raw(),
        P::MarginTop => s.margin.top.into_raw(),
        P::MarginRight => s.margin.right.into_raw(),
        P::MarginBottom => s.margin.bottom.into_raw(),
        P::MarginLeft => s.margin.left.into_raw(),
        P::Top => s.inset.top.into_raw(),
        P::Right => s.inset.right.into_raw(),
        P::Bottom => s.inset.bottom.into_raw(),
        P::Left => s.inset.left.into_raw(),
        P::BorderTopWidth => s.border.top.into_raw(),
        P::BorderRightWidth => s.border.right.into_raw(),
        P::BorderBottomWidth => s.border.bottom.into_raw(),
        P::BorderLeftWidth => s.border.left.into_raw(),
        _ => return Raw::None,
    })
}

/// The value of a layout property of a style. `keywords`: the node's `interpolate-size` is
/// `allow-keywords` (CSS Values 5), and a size keyword of `width` or `height` is the size it
/// gives (`calc-size(<keyword>, size)`), which interpolates with a length; else it is `Null`.
pub(crate) fn get(s: &Style, prop: StyleProp, calcs: &Calcs, keywords: bool) -> StyleValue {
    match raw(s, prop) {
        Raw::Number(n) => StyleValue::Number(n),
        Raw::Length(l) => match length(l, calcs) {
            StyleValue::Null if keywords && matches!(prop, StyleProp::Width | StyleProp::Height) => {
                keyword_size(l)
            }
            v => v,
        },
        Raw::None => StyleValue::Null,
    }
}

/// A size keyword as the size it gives, in the prefix form of `css_motion::interp`; `Null` for
/// what is no plain size keyword (`fit-content(…)` with a limit).
fn keyword_size(raw: CompactLength) -> StyleValue {
    use css_schema::SizeBasis as B;
    let basis = match raw.tag() {
        CompactLength::AUTO_TAG => B::Auto,
        CompactLength::MIN_CONTENT_TAG => B::MinContent,
        CompactLength::MAX_CONTENT_TAG => B::MaxContent,
        CompactLength::FIT_CONTENT_KEYWORD_TAG => B::FitContent,
        CompactLength::STRETCH_TAG => B::Stretch,
        _ => return StyleValue::Null,
    };
    StyleValue::Numbers([op::SIZE, f32::from(basis.code())].as_slice().into())
}

/// Whether a layout property takes negative values: the margins and the insets. Sizes,
/// paddings, gaps and border widths don't (a spring may overshoot below 0).
fn signed(prop: StyleProp) -> bool {
    use StyleProp as P;
    matches!(
        prop,
        P::MarginTop
            | P::MarginRight
            | P::MarginBottom
            | P::MarginLeft
            | P::Top
            | P::Right
            | P::Bottom
            | P::Left
    )
}

/// Sets a layout property of a style to an interpolated value (never `Null`). A value with a
/// length and a percentage, or with another expression, becomes a `calc()` in `calcs`: its
/// handle is pending there until the caller takes it for the node.
fn set(s: &mut Style, prop: StyleProp, v: &StyleValue, calcs: &mut Calcs) {
    use StyleProp as P;
    if let StyleValue::Number(n) = v {
        match prop {
            P::FlexGrow => s.flex_grow = n.max(0.0),
            P::FlexShrink => s.flex_shrink = n.max(0.0),
            _ => {}
        }
        return;
    }
    let floor = |n: f32| if signed(prop) { n } else { n.max(0.0) };
    let raw = match interp::linear(v) {
        Some((pt, 0.0)) => CompactLength::length(floor(pt)),
        Some((0.0, fraction)) => CompactLength::percent(floor(fraction)),
        _ => {
            let Some(expr) = expression(v) else {
                return;
            };
            // The used value of a property that takes no negative value is 0 at least.
            let expr = if signed(prop) {
                expr
            } else {
                CalcExpr::Max(vec![expr, CalcExpr::Linear(0.0, 0.0)])
            };
            CompactLength::calc(calcs.add(expr))
        }
    };
    assign(s, prop, raw);
}

/// A length, a percentage or a `calc()` in the forms of `css_motion::interp` as an expression.
fn expression(v: &StyleValue) -> Option<CalcExpr> {
    match (interp::linear(v), v) {
        (Some((pt, fraction)), _) => Some(CalcExpr::Linear(pt, fraction)),
        (None, StyleValue::Numbers(e)) => match decode(e) {
            Some((expr, [])) => Some(expr),
            _ => None,
        },
        _ => None,
    }
}

/// Sets a layout property of a style to a value in flight toward `end`, laid out a whole number
/// of grid steps (`1 / scale` pt; `scale` 0: no grid) from `end`'s value. Between two lengths, or
/// two values of the same percentage, the difference is known now; otherwise the value is a
/// `calc()` that [`Calcs::add_stepped`] rounds against its end at layout. A value that reads a
/// size keyword (`calc-size()`) is set as it is: its end moves with the content it measures.
fn set_in_flight(
    s: &mut Style,
    prop: StyleProp,
    v: &StyleValue,
    end: &StyleValue,
    scale: f32,
    calcs: &mut Calcs,
) {
    if scale <= 0.0 {
        set(s, prop, v, calcs);
        return;
    }
    if let (Some((pt, fraction)), Some((end_pt, end_fraction))) =
        (interp::linear(v), interp::linear(end))
        && fraction == end_fraction
    {
        let (pt, end_pt, k) = (f64::from(pt), f64::from(end_pt), f64::from(scale));
        let stepped = end_pt + ((pt - end_pt) * k).round() / k;
        set(
            s,
            prop,
            &interp::from_linear(stepped as f32, fraction),
            calcs,
        );
        return;
    }
    let (Some(expr), Some(end)) = (expression(v), expression(end)) else {
        set(s, prop, v, calcs);
        return;
    };
    if expr.size_basis().is_some() || end.size_basis().is_some() {
        set(s, prop, v, calcs);
        return;
    }
    let (expr, end, min) = if signed(prop) {
        (expr, end, f32::NEG_INFINITY)
    } else {
        let zero = || CalcExpr::Linear(0.0, 0.0);
        (
            CalcExpr::Max(vec![expr, zero()]),
            CalcExpr::Max(vec![end, zero()]),
            0.0,
        )
    };
    assign(
        s,
        prop,
        CompactLength::calc(calcs.add_stepped(expr, end, scale, min)),
    );
}

/// Writes a length, a percentage or a `calc()` into the field of a layout property.
fn assign(s: &mut Style, prop: StyleProp, raw: CompactLength) {
    use StyleProp as P;
    // SAFETY: `raw` is a length, a percentage or a `calc()`, which each of the three types
    // takes (it is never `auto` or a keyword).
    let (dim, lpa, lp) = unsafe {
        (
            Dimension::from_raw(raw),
            LengthPercentageAuto::from_raw(raw),
            LengthPercentage::from_raw(raw),
        )
    };
    match prop {
        P::FlexBasis => s.flex_basis = dim,
        P::RowGap => s.gap.height = lp,
        P::ColumnGap => s.gap.width = lp,
        P::Width => s.size.width = dim,
        P::Height => s.size.height = dim,
        P::MinWidth => s.min_size.width = lpa,
        P::MinHeight => s.min_size.height = lpa,
        P::MaxWidth => s.max_size.width = lpa,
        P::MaxHeight => s.max_size.height = lpa,
        P::PaddingTop => s.padding.top = lp,
        P::PaddingRight => s.padding.right = lp,
        P::PaddingBottom => s.padding.bottom = lp,
        P::PaddingLeft => s.padding.left = lp,
        P::MarginTop => s.margin.top = lpa,
        P::MarginRight => s.margin.right = lpa,
        P::MarginBottom => s.margin.bottom = lpa,
        P::MarginLeft => s.margin.left = lpa,
        P::Top => s.inset.top = lpa,
        P::Right => s.inset.right = lpa,
        P::Bottom => s.inset.bottom = lpa,
        P::Left => s.inset.left = lpa,
        P::BorderTopWidth => s.border.top = lp,
        P::BorderRightWidth => s.border.right = lp,
        P::BorderBottomWidth => s.border.bottom = lp,
        P::BorderLeftWidth => s.border.left = lp,
        _ => {}
    }
}

/// In a style change of a node with motion state: `target` is the layout style its CSS says
/// now. Starts, retargets, reverses or cancels the transitions of the layout properties that
/// changed (CSS Transitions 1 §3, as for visual styles), and returns the style to lay the node
/// out with at this moment: `target`, or a copy with the properties that transition or that
/// its keyframe animations animate where they are now.
/// `entering`: the node starts being rendered (what ran is dropped, and nothing transitions
/// but from `enter`, the layout values of its `@starting-style`: CSS Transitions 2 §3.3).
/// `important`: the layout fields an `!important` declaration of it sets (`style::field`
/// bits), which no animation overrides.
#[allow(clippy::too_many_arguments)]
pub(crate) fn changed(
    motion: &mut Motion,
    calcs: &mut Calcs,
    css: &mut node::CssNode,
    n: *mut Node,
    entering: bool,
    enter: Option<&[(StyleProp, StyleValue)]>,
    target: Option<Rc<Style>>,
    scale: f32,
    important: u64,
) -> Option<Rc<Style>> {
    let Some(state) = css.motion.as_mut() else {
        return target;
    };
    // Nothing to decide for a node none of whose transitions is of a layout property, declared
    // or running, and none of whose animations animates one: every change of its layout style
    // is immediate (the decision `change` would make for each property, without making it).
    let concerned = state
        .declared
        .as_deref()
        .is_some_and(Declared::transitions_layout)
        || state
            .transitions
            .running
            .iter()
            .any(|r| interp::is_layout(r.prop));
    let animates = state.animates_layout();
    if !concerned && !animates && state.layout_target.is_none() && state.overrides.is_empty() {
        return target;
    }
    let now = motion.now();
    let keywords = css
        .paint_inherited
        .as_deref()
        .is_some_and(css_paint::Inherited::interpolates_keywords);
    let old = state.layout_target.clone().or_else(|| css.computed.clone());
    let Some(new) = target.clone() else {
        // Nothing of CSS reaches it any more.
        for p in LAYOUT {
            state.transitions.forget(p);
        }
        rest(motion, calcs, state, n);
        crate::motion::settle(css);
        crate::motion::track_holding(motion, css, n);
        return target;
    };
    match old {
        Some(old) if !entering => {
            let declared: Option<Rc<Declared>> = state.declared.clone();
            if concerned && !Rc::ptr_eq(&old, &new) {
                for prop in LAYOUT {
                    if raw(&old, prop) == raw(&new, prop) {
                        continue;
                    }
                    let (a, b) = (get(&old, prop, calcs, keywords), get(&new, prop, calcs, keywords));
                    let before_it = state.transition_of(prop);
                    let decision = state
                        .transitions
                        .change(declared.as_deref(), prop, &a, &b, now);
                    state.note_transition(prop, before_it, now);
                    match decision {
                        // A layout value that can't be interpolated changes at once: a flip at
                        // half time would be a second layout jump with nothing in between.
                        Decision::Hold { .. } => state.transitions.forget(prop),
                        Decision::Start(_) | Decision::Jump | Decision::Nothing => {}
                    }
                }
            }
        }
        _ => {
            if !state.transitions.running.is_empty() {
                for p in LAYOUT {
                    state.transitions.forget(p);
                }
            }
            // It starts being rendered: its before-change style is its `@starting-style`.
            if let (true, Some(start)) = (concerned, enter) {
                let declared: Option<Rc<Declared>> = state.declared.clone();
                for (prop, from) in start {
                    let to = get(&new, *prop, calcs, keywords);
                    if *from == to {
                        continue;
                    }
                    let decision =
                        state
                            .transitions
                            .change(declared.as_deref(), *prop, from, &to, now);
                    state.note_transition(*prop, None, now);
                    if let Decision::Hold { .. } = decision {
                        state.transitions.forget(*prop);
                    }
                }
            }
        }
    }
    state.transitions.prune(now);
    let running = state
        .transitions
        .running
        .iter()
        .any(|r| interp::is_layout(r.prop));
    let out = if running || animates {
        state.layout_target = Some(Rc::clone(&new));
        state.layout_important = important;
        let step = stepped(&new, state, now, scale, calcs, keywords);
        calcs.claim(&state.layout_calcs, n as usize);
        list(motion, state, n, step.frames);
        state.layout_wake = step.wake;
        // A key frame's keyword came or went: the cascade runs once more with it.
        state.overrides_due |= step.overrides_changed;
        Some(if step.style == *new {
            new
        } else {
            Rc::new(step.style)
        })
    } else {
        rest(motion, calcs, state, n);
        Some(new)
    };
    crate::motion::settle(css);
    crate::motion::track_holding(motion, css, n);
    out
}

/// The node's layout is its target's again: nothing in flight, no frames, no key frame's
/// keyword in its cascade (it is cascaded once more without them if it had any).
fn rest(
    motion: &mut Motion,
    calcs: &mut Calcs,
    state: &mut crate::motion::NodeMotion,
    n: *mut Node,
) {
    state.layout_target = None;
    state.layout_important = 0;
    state.layout_wake = None;
    list(motion, state, n, false);
    calcs.release(std::mem::take(&mut state.layout_calcs));
    if !state.overrides.is_empty() {
        state.overrides.clear();
        state.overrides_due = true;
    }
}

/// Whether the node's layout needs a frame at every display frame from now on.
fn list(motion: &mut Motion, state: &mut crate::motion::NodeMotion, n: *mut Node, on: bool) {
    state.layout_frames = on;
    crate::motion::list_frames(motion, state, n);
}

/// A node's layout style at a moment.
struct Step {
    style: Style,
    /// A keyframe animation of a layout property is in its iterations: the node needs a
    /// frame at every display frame.
    frames: bool,
    /// When one of them leaves its delay (clock seconds), if one waits.
    wake: Option<f64>,
    /// The key frames' keywords in its cascade (`NodeMotion::overrides`) are others now.
    overrides_changed: bool,
}

/// What a key frame says of a layout property.
enum Side<'a> {
    /// Nothing: the node's own value (CSS's implicit key frames).
    Base,
    /// A value that interpolates.
    Value(&'a StyleValue),
    /// A value that doesn't (`auto`, a keyword, `inherit`): its declarations, which the cascade
    /// takes while the key frame shows.
    Decls(&'a [Decl]),
}

/// `target` with every transitioning layout property where it is at `now`, and over them the
/// layout properties its keyframe animations animate.
///
/// A length in flight is laid out a whole number of grid steps from its end value (`scale`
/// pixels per pt; 0: no grid), percentages and `calc()` included ([`set_in_flight`]). The frames
/// are snapped against their absolute position (`apply::snap`, Yoga's rule), so a block that
/// grows or moves by a fraction of a step changes the size of what follows it by a step here and
/// there, at every frame: for a host, a resize that draws its paint again. By whole steps, what
/// follows only moves. Rounding the distance to the end, not the value itself, keeps the sum of
/// two values in flight with the same timing (one grows as the other shrinks): what follows them
/// stays. This departs from CSS by at most half a step, only while the value is between two
/// styles or two key frames: the value before a transition's first frame, its end value and a
/// key frame's own value are exact. A value that reads a size keyword is left as it is.
///
/// A value between a length and a percentage is a `calc()` of the node's own, kept with its
/// motion state: those of the style it had until now are released here, after the new ones
/// were made (so that no handle of the old style is one of the new).
fn stepped(
    target: &Style,
    state: &mut crate::motion::NodeMotion,
    now: f64,
    scale: f32,
    calcs: &mut Calcs,
    keywords: bool,
) -> Step {
    let mut style = target.clone();
    let mut frames = false;
    let mut wake: Option<f64> = None;
    let mut wake_at = |at: f64| {
        if at > now {
            wake = Some(wake.map_or(at, |w| w.min(at)));
        }
    };
    for r in &state.transitions.running {
        if interp::is_layout(r.prop) {
            if r.active_at(now) {
                frames = true;
            } else {
                wake_at(r.starts_at());
            }
            let p = r.progress(now);
            if let Some(v) = r.current_at(now, p) {
                if p > 0.0 {
                    set_in_flight(&mut style, r.prop, &v, &r.to, scale, calcs);
                } else {
                    set(&mut style, r.prop, &v, calcs);
                }
            }
        }
    }
    let mut overrides: Vec<Decl> = Vec::new();
    // An animation of a property shows over a transition of it (as a host's keyframe
    // animation does over its transition), a later animation over an earlier one.
    if let (Some(declared), Some(keyframes), false) = (
        state.declared.clone(),
        state.keyframes.clone(),
        state.hidden,
    ) {
        for (i, (item, run)) in declared
            .animations
            .iter()
            .zip(&state.animations.running)
            .enumerate()
        {
            let Some((tracks, decls)) = keyframes.layout(i) else {
                continue;
            };
            let elapsed = run.elapsed(now);
            let at = sample::at(item, elapsed);
            if run.paused_at.is_none() {
                match at.phase {
                    Phase::Active => frames = true,
                    Phase::Before => {
                        if let Some(dt) = sample::until_phase_change(item, elapsed) {
                            wake_at(now + dt);
                        }
                    }
                    Phase::After => {}
                }
            }
            let Some(progress) = at.progress else {
                continue;
            };
            for track in tracks {
                // An `!important` declaration beats an animation (CSS Cascade 5 §6.1).
                if crate::style::important_bit(track.style)
                    .is_some_and(|b| state.layout_important & (1u64 << b) != 0)
                {
                    continue;
                }
                let Some((a, b, share)) = sample::segment(&track.frames, progress) else {
                    continue;
                };
                let side = |i: usize| match &track.frames[i].value {
                    None => Side::Base,
                    Some(StyleValue::Int(k)) => decls
                        .get(*k as usize)
                        .map_or(Side::Base, |d| Side::Decls(d)),
                    Some(v) => Side::Value(v),
                };
                // A key frame's value over the node's own (`animation-composition`).
                let composed = |v: &StyleValue| {
                    if item.composition == css_schema::motion::Composition::Replace {
                        v.clone()
                    } else {
                        let base = get(target, track.style, calcs, keywords);
                        css_motion::compose::compose(track.style, &base, v, item.composition)
                    }
                };
                // A side as a value that interpolates, when it is one.
                let value = |s: &Side<'_>| match s {
                    Side::Value(v) => Some(composed(v)),
                    Side::Base => {
                        Some(get(target, track.style, calcs, keywords)).filter(|v| *v != StyleValue::Null)
                    }
                    Side::Decls(_) => None,
                };
                let (from, to) = (side(a), side(b));
                let between = a != b && share != 0.0 && share != 1.0;
                let mixed = match (value(&from), value(&to)) {
                    (Some(x), Some(y)) if between => {
                        interp::layout_mix(&x, &y, share).map(|v| (v, y))
                    }
                    _ => None,
                };
                if let Some((v, end)) = mixed {
                    set_in_flight(&mut style, track.style, &v, &end, scale, calcs);
                    continue;
                }
                // At a key frame, or between values that don't interpolate: one of the two,
                // the second from the eased middle on (CSS's discrete animation).
                let shown = if a == b || share >= 0.5 { to } else { from };
                match shown {
                    Side::Value(v) => {
                        let v = composed(v);
                        set(&mut style, track.style, &v, calcs);
                    }
                    Side::Decls(d) => overrides.extend(d.iter().cloned()),
                    Side::Base => {}
                }
            }
        }
    }
    let made = calcs.take_pending();
    calcs.release(std::mem::replace(&mut state.layout_calcs, made));
    let overrides_changed = overrides != state.overrides;
    if overrides_changed {
        state.overrides = overrides;
    }
    Step {
        style,
        frames,
        wake,
        overrides_changed,
    }
}

/// A frame at `now` for a node whose layout is in motion: the style to lay it out with, and
/// whether its cascade must run again (a key frame's keyword came or went). `None` when it has
/// nothing in motion any more. When its last layout transition has ended and no animation
/// animates its layout, the style is its target itself.
pub(crate) fn step(
    motion: &mut Motion,
    calcs: &mut Calcs,
    css: &mut node::CssNode,
    n: *mut Node,
    now: f64,
    scale: f32,
) -> Option<(Rc<Style>, bool)> {
    let keywords = css
        .paint_inherited
        .as_deref()
        .is_some_and(css_paint::Inherited::interpolates_keywords);
    let state = css.motion.as_mut()?;
    let target = state.layout_target.clone()?;
    state.transitions.prune(now);
    let running = state
        .transitions
        .running
        .iter()
        .any(|r| interp::is_layout(r.prop));
    let out = if running || state.animates_layout() {
        let step = stepped(&target, state, now, scale, calcs, keywords);
        calcs.claim(&state.layout_calcs, n as usize);
        list(motion, state, n, step.frames);
        state.layout_wake = step.wake;
        (Rc::new(step.style), step.overrides_changed)
    } else {
        let restyle = !state.overrides.is_empty();
        rest(motion, calcs, state, n);
        // The tick has it cascaded again: not this style change's to do.
        state.overrides_due = false;
        (target, restyle)
    };
    crate::motion::settle(css);
    crate::motion::track_holding(motion, css, n);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pt(n: f32) -> StyleValue {
        interp::from_linear(n, 0.0)
    }

    /// The used value of `prop` in `s`, of a basis of `basis` pt.
    fn used(s: &Style, prop: StyleProp, calcs: &Calcs, basis: f32) -> f32 {
        let Raw::Length(raw) = raw(s, prop) else {
            panic!("not a length")
        };
        match raw.tag() {
            CompactLength::LENGTH_TAG => raw.value(),
            CompactLength::PERCENT_TAG => raw.value() * basis,
            _ => calcs.resolve(raw.calc_value(), basis),
        }
    }

    #[test]
    fn a_length_in_flight_is_a_whole_number_of_steps_from_its_end() {
        use StyleProp as P;
        let mut calcs = Calcs::default();
        let mut s = Style::default();
        let mut flight = |v: StyleValue, end: StyleValue, scale: f32, calcs: &mut Calcs| {
            set_in_flight(&mut s, P::MarginTop, &v, &end, scale, calcs);
            used(&s, P::MarginTop, calcs, 300.0)
        };
        // An end on the grid: the value is on it too.
        assert_eq!(flight(pt(133.4665), pt(20.0), 1.0, &mut calcs), 133.0);
        assert_eq!(flight(pt(133.4665), pt(20.0), 2.0, &mut calcs), 133.5);
        assert_eq!(
            flight(pt(133.4665), pt(20.0), 3.0, &mut calcs),
            (20.0 + 340.0 / 3.0) as f32
        );
        assert_eq!(flight(pt(-0.3), pt(0.0), 2.0, &mut calcs), -0.5);
        // An end off the grid: whole steps from it.
        assert_eq!(flight(pt(133.4665), pt(20.2), 1.0, &mut calcs), 133.2);
        // No grid (a host that doesn't snap).
        assert_eq!(flight(pt(133.4665), pt(20.0), 0.0, &mut calcs), 133.4665);
        // A length toward a percentage, resolved against the same basis (300 pt): 110.19 toward 30.
        let mixed = interp::from_linear(10.2, 0.3333);
        assert_eq!(
            flight(mixed, interp::from_linear(0.0, 0.1), 1.0, &mut calcs),
            110.0
        );
        // The same percentage at both ends, lengths apart: known without the basis.
        let v = interp::from_linear(10.4, 0.5);
        assert_eq!(
            flight(v, interp::from_linear(4.0, 0.5), 1.0, &mut calcs),
            160.0
        );
        // A property that takes no negative value stays at 0 at least.
        set_in_flight(
            &mut s,
            P::PaddingTop,
            &interp::from_linear(0.2, 0.0),
            &interp::from_linear(-0.0, 0.1),
            1.0,
            &mut calcs,
        );
        assert!(used(&s, P::PaddingTop, &calcs, 3.0) >= 0.0);
        // A number (flex-grow) is not a length.
        set_in_flight(
            &mut s,
            P::FlexGrow,
            &StyleValue::Number(0.25),
            &StyleValue::Number(1.0),
            3.0,
            &mut calcs,
        );
        assert_eq!(s.flex_grow, 0.25);
    }
}

#[cfg(test)]
mod expression_tests {
    use super::*;

    #[test]
    fn an_expression_goes_through_the_prefix_form_and_back() {
        let e = CalcExpr::Max(vec![
            CalcExpr::Linear(40.0, 0.0),
            CalcExpr::Min(vec![
                CalcExpr::Linear(0.0, 0.1),
                CalcExpr::Scale(
                    Box::new(CalcExpr::Sum(vec![
                        CalcExpr::Linear(60.0, 0.0),
                        CalcExpr::Linear(-2.0, 0.5),
                    ])),
                    0.25,
                ),
            ]),
        ]);
        let mut out = Vec::new();
        encode(&e, &mut out);
        assert_eq!(decode(&out), Some((e, &[][..])));
        // What is no expression is none.
        assert_eq!(decode(&[op::SUM, 2.0, op::LINEAR, 1.0, 0.0]), None);
        assert_eq!(decode(&[9.0, 1.0]), None);
        assert_eq!(decode(&[]), None);
    }

    #[test]
    fn a_calc_of_a_style_is_read_as_a_length() {
        let mut calcs = Calcs::default();
        let linear = CompactLength::calc(calcs.add(CalcExpr::Linear(-20.0, 1.0)));
        assert_eq!(length(linear, &calcs), interp::from_linear(-20.0, 1.0));
        let min = CalcExpr::Min(vec![
            CalcExpr::Linear(0.0, 1.0),
            CalcExpr::Linear(400.0, 0.0),
        ]);
        let handle = CompactLength::calc(calcs.add(min.clone()));
        let StyleValue::Numbers(e) = length(handle, &calcs) else {
            panic!()
        };
        assert_eq!(decode(&e), Some((min, &[][..])));
        assert_eq!(length(CompactLength::auto(), &calcs), StyleValue::Null);
    }

    #[test]
    fn a_value_in_flight_is_set_as_a_length_a_percentage_or_a_calc() {
        let mut calcs = Calcs::default();
        let mut s = Style::default();
        set(
            &mut s,
            StyleProp::Width,
            &interp::from_linear(75.0, 0.125),
            &mut calcs,
        );
        assert!(s.size.width.into_raw().is_plain_calc());
        assert_eq!(
            calcs.resolve(s.size.width.into_raw().calc_value(), 400.0),
            125.0
        );
        set(
            &mut s,
            StyleProp::Width,
            &interp::from_linear(75.0, 0.0),
            &mut calcs,
        );
        assert_eq!(s.size.width, Dimension::length(75.0));
        set(
            &mut s,
            StyleProp::Width,
            &interp::from_linear(0.0, 0.5),
            &mut calcs,
        );
        assert_eq!(s.size.width, Dimension::percent(0.5));
        // A size is never negative, whatever a spring does; a margin may be.
        set(
            &mut s,
            StyleProp::Width,
            &interp::from_linear(-30.0, 0.05),
            &mut calcs,
        );
        assert_eq!(
            calcs.resolve(s.size.width.into_raw().calc_value(), 400.0),
            0.0
        );
        set(
            &mut s,
            StyleProp::MarginLeft,
            &interp::from_linear(-30.0, 0.05),
            &mut calcs,
        );
        assert_eq!(
            calcs.resolve(s.margin.left.into_raw().calc_value(), 400.0),
            -10.0
        );
        set(
            &mut s,
            StyleProp::Width,
            &interp::from_linear(-30.0, 0.0),
            &mut calcs,
        );
        assert_eq!(s.size.width, Dimension::length(0.0));
    }
}

#[cfg(test)]
mod handle_tests {
    //! The `calc()`s of a style in flight are the node's own: none is left in the engine's
    //! table when the transition ends, is cancelled, or the node goes.

    use std::cell::Cell;
    use std::ffi::c_void;

    use crate::css_ffi::*;
    use crate::ffi::*;
    use crate::motion_ffi::*;

    thread_local! {
        static NOW: Cell<f64> = const { Cell::new(100.0) };
    }

    unsafe extern "C" fn now() -> f64 {
        NOW.with(Cell::get)
    }
    unsafe extern "C" fn motion(_: *mut c_void, _: *const u8, _: usize) {}
    unsafe extern "C" fn schedule(_: u8, _: f64) {}
    unsafe extern "C" fn paint(_: *mut c_void, _: *const u8, _: usize) {}
    unsafe extern "C" fn resized(_: *mut c_void) {}
    unsafe extern "C" fn text_changed(_: *mut c_void) {}
    unsafe extern "C" fn on_frame(_: *mut c_void, _: f32, _: f32, _: f32, _: f32) {}

    fn live() -> usize {
        crate::css::ENGINE.with(|e| e.borrow().calcs.live())
    }

    fn class(n: *mut crate::Node, class: &str) {
        unsafe { nuc_node_set_class_name(n, class.as_ptr().cast(), class.len()) };
    }

    #[test]
    fn the_calcs_of_a_style_in_flight_leave_with_it() {
        nuc_set_animator(Some(now), Some(motion), Some(schedule), None);
        nuc_set_painter(Some(paint), Some(resized), Some(text_changed));
        let css = ".a { width: 100px; height: 20px; padding-left: 4px; \
                        transition: width 1s linear, padding-left 1s linear; } \
                   .a.pc { width: 50%; padding-left: 10%; } \
                   .a.c { width: calc(100% - 20px); padding-left: 10%; } .b { transition: none; }";
        let compiled = css_compiler::compile(&[("app.css", css)]).unwrap();
        let bytes = postcard::to_allocvec(&compiled.sheet).unwrap();
        assert_eq!(
            unsafe { nuc_set_stylesheet(bytes.as_ptr(), bytes.len()) },
            0
        );
        let root = NLCreate(1.0);
        let a = NLCreate(1.0);
        unsafe {
            nuc_node_set_element(a, 1);
            NLSetFrameCallback(a, std::ptr::null_mut(), Some(on_frame));
            NLAppendChild(root, a);
        }
        class(a, "a");
        let solve = || unsafe {
            NLSolve(root, 300.0, 600.0);
            NLApplyLayout(root);
        };
        solve();
        assert_eq!(live(), 0);
        // In flight: one `calc()` for each of the two properties, replaced at every frame.
        NOW.set(200.0);
        class(a, "a pc");
        solve();
        nuc_motion_tick(200.25);
        assert_eq!(live(), 2);
        nuc_motion_tick(200.5);
        assert_eq!(live(), 2);
        // At its end: none.
        nuc_motion_tick(201.5);
        assert_eq!(live(), 0);
        // Back, and cancelled mid-way by losing the transition.
        NOW.set(210.0);
        class(a, "a");
        solve();
        nuc_motion_tick(210.5);
        assert_eq!(live(), 2);
        NOW.set(210.5);
        class(a, "a b");
        solve();
        assert_eq!(live(), 0);
        // To a style with a `calc()` of its own: that one stays, the ones in flight go.
        class(a, "a");
        solve();
        NOW.set(220.0);
        class(a, "a c");
        solve();
        nuc_motion_tick(220.5);
        assert_eq!(live(), 3);
        nuc_motion_tick(221.5);
        assert_eq!(live(), 1);
        // A node destroyed in flight takes its own with it.
        NOW.set(230.0);
        class(a, "a");
        solve();
        nuc_motion_tick(230.5);
        assert_eq!(live(), 2);
        unsafe {
            NLRemoveChild(root, a);
            NLDestroy(a);
        }
        assert_eq!(live(), 0);
    }
}
