//! Transitions and keyframe animations of the text properties that size a text and inherit:
//! `font-size`, `line-height`, `letter-spacing`. No compositor animates them (a text is laid out
//! again at each size), and a value in flight can't be written into one label: the node's
//! children inherit it and every `em` length under it follows it. So the value in flight joins
//! the node's own cascade as a declaration (`NodeMotion::metrics`, where CSS puts animations:
//! above the normal declarations, below the `!important` ones), and the node is styled again at
//! every frame; what it hands down reaches its subtree through the restyle that exists.
//!
//! The decision is made on the node's computed values, not on a label's paint: a container that
//! declares `transition: font-size` moves every text under it, as in a browser.

use std::rc::Rc;

use css_motion::interp::{self, METRICS};
use css_motion::sample::{self, Phase};
use css_motion::{Decision, Declared};
use css_paint::StyleValue;
use css_schema::{FontSize, Length, LengthUnit, LineHeight, Style as Decl, StyleProp};

use crate::motion::{Motion, NodeMotion};
use crate::node::{self, Node};

/// A node's computed `font-size`, `line-height` and `letter-spacing` ([`METRICS`]' order).
pub(crate) type Metrics = [StyleValue; 3];

/// The metrics of a computed style.
pub(crate) fn of(inherited: &css_paint::Inherited) -> Metrics {
    METRICS.map(|p| inherited.text_metric(p))
}

/// Whether a node's declarations can put a text metric in motion: a transition of one, or a
/// key frame that declares one.
pub(crate) fn concerns(
    declared: Option<&Declared>,
    keyframes: Option<&crate::motion::Keyframes>,
) -> bool {
    declared.is_some_and(|d| METRICS.iter().any(|p| d.transition_for(*p).is_some()))
        || keyframes.is_some_and(|k| k.has_metrics())
}

/// A metric's value as a declaration; `None` for what is no value of it.
fn decl(prop: StyleProp, v: &StyleValue) -> Option<Decl> {
    let px = |n: f32| Length::px(n);
    let em = |k: f32| Length {
        value: k,
        unit: LengthUnit::Em,
    };
    Some(match (prop, v) {
        // A size is never negative, whatever a spring does.
        (StyleProp::FontSize, StyleValue::Number(n)) => {
            Decl::FontSize(FontSize::Length(px(n.max(0.0))))
        }
        (StyleProp::LineHeight, StyleValue::Number(n)) => {
            Decl::LineHeight(LineHeight::Length(px(n.max(0.0))))
        }
        (StyleProp::LineHeight, StyleValue::Em(k)) => {
            Decl::LineHeight(LineHeight::Number(k.max(0.0)))
        }
        (StyleProp::LineHeight, StyleValue::Null) => Decl::LineHeight(LineHeight::Normal),
        (StyleProp::LetterSpacing, StyleValue::Number(n)) => Decl::LetterSpacing(Some(px(*n))),
        (StyleProp::LetterSpacing, StyleValue::Em(k)) => Decl::LetterSpacing(Some(em(*k))),
        (StyleProp::LetterSpacing, StyleValue::Null) => Decl::LetterSpacing(None),
        _ => return None,
    })
}

/// A share `p` of the way between two values of a metric that interpolate.
fn mix(prop: StyleProp, a: &StyleValue, b: &StyleValue, p: f64) -> Option<StyleValue> {
    let (x, y) = (interp::components(prop, a)?, interp::components(prop, b)?);
    if x.len() != y.len() {
        return None;
    }
    let mut at = [0.0; 4];
    for (i, (x, y)) in x.iter().zip(y.iter()).enumerate() {
        at[i] = x + (y - x) * p;
    }
    interp::from_components(prop, &at[..x.len()], b)
}

/// The node's metrics in motion at `now`, as declarations for its cascade; whether one of them
/// needs a frame at every display frame; and when a keyframe animation of one leaves its
/// delay. `target`: its metrics as its CSS says them (a key frame without a value shows them).
fn in_flight(state: &NodeMotion, now: f64) -> (Vec<Decl>, bool, Option<f64>) {
    let mut out: Vec<(StyleProp, Decl)> = Vec::new();
    let mut put = |prop: StyleProp, v: &StyleValue| {
        if let Some(d) = decl(prop, v) {
            out.retain(|(p, _)| *p != prop);
            out.push((prop, d));
        }
    };
    let mut frames = false;
    let mut wake: Option<f64> = None;
    let mut wake_at = |at: f64| {
        if at > now {
            wake = Some(wake.map_or(at, |w| w.min(at)));
        }
    };
    for r in &state.transitions.running {
        if interp::is_metric(r.prop) {
            if r.active_at(now) {
                frames = true;
            } else {
                wake_at(r.starts_at());
            }
            if let Some(v) = r.current(now) {
                put(r.prop, &v);
            }
        }
    }
    // An animation of a metric shows over a transition of it, a later one over an earlier.
    if let (Some(declared), Some(keyframes), Some(target), false) = (
        state.declared.as_ref(),
        state.keyframes.as_ref(),
        state.metric_last.as_ref(),
        state.hidden,
    ) {
        for (i, (item, run)) in declared
            .animations
            .iter()
            .zip(&state.animations.running)
            .enumerate()
        {
            let Some(tracks) = keyframes.metrics(i) else {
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
                let Some(index) = METRICS.iter().position(|p| *p == track.style) else {
                    continue;
                };
                let Some((a, b, share)) = sample::segment(&track.frames, progress) else {
                    continue;
                };
                // A key frame without a value is the node's own; one with a value shows it
                // over the node's own, as `animation-composition` says.
                let side = |i: usize| match &track.frames[i].value {
                    None => target[index].clone(),
                    Some(v) => css_motion::compose::compose(
                        track.style,
                        &target[index],
                        v,
                        item.composition,
                    ),
                };
                let (from, to) = (side(a), side(b));
                let between = a != b && share != 0.0 && share != 1.0;
                let shown = if between && interp::interpolable(track.style, &from, &to) {
                    mix(track.style, &from, &to, share)
                } else {
                    None
                }
                // At a key frame, or between values with nothing between them: one of the
                // two, the second from the eased middle on.
                .unwrap_or(if a == b || share >= 0.5 { to } else { from });
                put(track.style, &shown);
            }
        }
    }
    (out.into_iter().map(|(_, d)| d).collect(), frames, wake)
}

/// In a style change of a node with motion state: `target` is its metrics as its CSS says them
/// now (its cascade without the values in flight), when its declarations can put one in motion.
/// Starts, retargets, reverses or cancels their transitions (CSS Transitions 1 §3, as for every
/// other style) and brings the declarations in flight up to date; the caller cascades the node
/// once more when they changed (`NodeMotion::overrides_due`).
/// `entering`: the node starts being rendered: nothing transitions.
pub(crate) fn changed(
    motion: &mut Motion,
    css: &mut node::CssNode,
    n: *mut Node,
    entering: bool,
    target: Option<&Rc<Metrics>>,
) {
    let Some(state) = css.motion.as_mut() else {
        return;
    };
    if target.is_none() && state.metric_last.is_none() && state.metrics.is_empty() {
        return;
    }
    // Nothing of it in motion and what its CSS says unchanged (the same cascade result, or
    // the same values): the common case of a node that only declares `transition: all`. No
    // decision to make, nothing to bring up to date.
    let still = state.metrics.is_empty()
        && !state.metric_frames
        && state.metric_wake.is_none()
        && !state.keyframes.as_ref().is_some_and(|k| k.has_metrics())
        && !state
            .transitions
            .running
            .iter()
            .any(|r| interp::is_metric(r.prop));
    if still && let (Some(old), Some(new)) = (&state.metric_last, target) {
        if Rc::ptr_eq(old, new) {
            return;
        }
        // Another cascade result: its values are the before-change style from now on.
        if **old == **new || entering {
            state.metric_last = Some(Rc::clone(new));
            return;
        }
    }
    if still && entering && state.metric_last.is_none() {
        // Its first style: nothing transitions, and nothing is in motion.
        state.metric_last = target.cloned();
        return;
    }
    let now = motion.now();
    let old = match target {
        Some(t) => state.metric_last.replace(Rc::clone(t)),
        None => state.metric_last.take(),
    };
    let declared: Option<Rc<Declared>> = state.declared.clone();
    match (old.as_deref(), target.map(|t| &**t)) {
        (Some(old), Some(new)) if !entering => {
            for (i, prop) in METRICS.into_iter().enumerate() {
                if old[i] == new[i] {
                    // A transition no transition-property matches any more is cancelled.
                    if declared
                        .as_deref()
                        .is_none_or(|d| d.transition_for(prop).is_none())
                    {
                        state.transitions.forget(prop);
                    }
                    continue;
                }
                let before_it = state.transition_of(prop);
                let decision =
                    state
                        .transitions
                        .change(declared.as_deref(), prop, &old[i], &new[i], now);
                state.note_transition(prop, before_it, now);
                // A value with nothing between it and the old one changes at once: a flip at
                // half time would be a second jump of the layout.
                if let Decision::Hold { .. } = decision {
                    state.transitions.forget(prop);
                }
            }
        }
        _ => {
            for prop in METRICS {
                state.transitions.forget(prop);
            }
        }
    }
    refresh(motion, state, n, now, true);
    crate::motion::settle(css);
    crate::motion::track_holding(motion, css, n);
}

/// Brings the node's declarations in flight, its place on the list of nodes that get a frame at
/// every display frame, and its wake up to date; whether the declarations changed. In a style
/// change (`styling`) that asks for the cascade once more.
fn refresh(
    motion: &mut Motion,
    state: &mut NodeMotion,
    n: *mut Node,
    now: f64,
    styling: bool,
) -> bool {
    state.transitions.prune(now);
    let (decls, frames, wake) = in_flight(state, now);
    state.metric_frames = frames;
    crate::motion::list_frames(motion, state, n);
    state.metric_wake = wake;
    if decls == state.metrics {
        return false;
    }
    state.metrics = decls;
    if styling {
        state.overrides_due = true;
    }
    true
}

/// A frame at `now` for a node on the list of nodes in motion: whether its metrics in flight
/// changed, so that its cascade must run again.
pub(crate) fn step(motion: &mut Motion, css: &mut node::CssNode, n: *mut Node, now: f64) -> bool {
    let Some(state) = css.motion.as_mut() else {
        return false;
    };
    if state.metric_last.is_none() && state.metrics.is_empty() {
        return false;
    }
    let changed = refresh(motion, state, n, now, false);
    crate::motion::settle(css);
    crate::motion::track_holding(motion, css, n);
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_metric_in_flight_is_a_declaration() {
        assert_eq!(
            decl(StyleProp::FontSize, &StyleValue::Number(17.5)),
            Some(Decl::FontSize(FontSize::Length(Length::px(17.5))))
        );
        // A spring below zero is no size.
        assert_eq!(
            decl(StyleProp::FontSize, &StyleValue::Number(-2.0)),
            Some(Decl::FontSize(FontSize::Length(Length::px(0.0))))
        );
        assert_eq!(
            decl(StyleProp::LineHeight, &StyleValue::Em(1.4)),
            Some(Decl::LineHeight(LineHeight::Number(1.4)))
        );
        assert_eq!(
            decl(StyleProp::LineHeight, &StyleValue::Null),
            Some(Decl::LineHeight(LineHeight::Normal))
        );
        // A letter spacing may be negative.
        assert_eq!(
            decl(StyleProp::LetterSpacing, &StyleValue::Number(-0.5)),
            Some(Decl::LetterSpacing(Some(Length::px(-0.5))))
        );
        assert_eq!(decl(StyleProp::FontSize, &StyleValue::Null), None);
    }

    #[test]
    fn metrics_mix_in_their_unit() {
        let n = StyleValue::Number;
        assert_eq!(
            mix(StyleProp::FontSize, &n(14.0), &n(20.0), 0.5),
            Some(n(17.0))
        );
        assert_eq!(
            mix(
                StyleProp::LineHeight,
                &StyleValue::Em(1.0),
                &StyleValue::Em(2.0),
                0.25
            ),
            Some(StyleValue::Em(1.25))
        );
        assert_eq!(
            mix(StyleProp::LineHeight, &StyleValue::Null, &n(20.0), 0.5),
            None
        );
    }
}
