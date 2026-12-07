//! When a transition starts: CSS Transitions 1 §3 ("Starting of transitions"), per node.
//!
//! The engine calls [`Transitions::change`] for every visual style whose value changed in a
//! style change, with the value it had (what the host was last told) and the value it has now.
//! The answer says what the host gets: an animation to the new value, the new value at once,
//! or — a value that can't be interpolated, with `transition-behavior: allow-discrete` — the
//! new value later, at half time.
//!
//! Two things differ from the letter of §3 and give the same result:
//! - There is no set of completed transitions. It exists in the specification because the
//!   before-change style there is a computed style that a finished transition no longer
//!   affects; here "before" is the last value the host was told, which a finished transition
//!   has reached.
//! - The current value of a running transition is computed only where it is certain (the
//!   host's compositor interpolates, and a retarget starts from what is on screen): before its
//!   delay has passed a transition shows its start value; a discrete one shows its start value
//!   until its easing reaches 50 % and its end value after; a number-valued style (`opacity`,
//!   a simple `translate`, `scale` or `rotate`) is where its easing puts it, and so is a
//!   layout property, which the engine itself moves. Elsewhere — a color or a shadow in
//!   flight — the current value is unknown, and equal to nothing.

use css_schema::{Easing, StyleProp};

use css_paint::StyleValue;

use crate::decl::{Declared, TransitionItem};
use crate::easing::{self, Spring};
use crate::interp;
use crate::wire::{Curve, Transition};

/// A transition that was started and has not ended.
#[derive(Clone, Debug, PartialEq)]
pub struct Running {
    pub prop: StyleProp,
    /// When it was started, in seconds on the animator's clock.
    pub created: f64,
    /// Seconds from `created` to its first frame; negative: it starts that far in.
    pub delay: f64,
    /// Seconds it runs after the delay (a spring: until it is at rest).
    pub duration: f64,
    /// The time its easing is over, in seconds: `duration`, or a spring's perceptual duration.
    pub eased_over: f64,
    pub easing: Easing,
    /// Its start value when that is known (see the module's notes): `None` for one that took
    /// over a transition in flight.
    pub from: Option<StyleValue>,
    pub to: StyleValue,
    /// The reversing-adjusted start value (§3.1), when known.
    pub reversing_from: Option<StyleValue>,
    /// The reversing shortening factor (§3.1).
    pub factor: f64,
    /// The values don't interpolate: the style flips when the easing reaches 50 %.
    pub discrete: bool,
    /// A spring's start speed, as a share of its distance per second.
    pub v0: f64,
}

impl Running {
    /// When its active time begins (after its delay).
    pub fn starts_at(&self) -> f64 {
        self.created + self.delay
    }

    /// When it ends.
    pub fn end(&self) -> f64 {
        self.created + self.delay + self.duration
    }

    /// Whether it is in its active interval at `now` (`t == 0` counts as active).
    pub fn active_at(&self, now: f64) -> bool {
        now >= self.starts_at() && now < self.end()
    }

    /// Seconds into its active time at `now`; negative during its delay.
    fn active(&self, now: f64) -> f64 {
        now - self.created - self.delay
    }

    /// The output of its timing function at `now`: 0 during the delay.
    pub fn progress(&self, now: f64) -> f64 {
        let t = self.active(now);
        if t <= 0.0 {
            return 0.0;
        }
        match &self.easing {
            Easing::Spring(bounce) => {
                1.0 - Spring::new(self.eased_over, f64::from(*bounce))
                    .displacement(1.0, -self.v0, t)
            }
            e if self.eased_over > 0.0 => easing::ease(e, (t / self.eased_over).min(1.0)),
            _ => 1.0,
        }
    }

    /// The change of its progress per second at `now`.
    fn rate(&self, now: f64) -> f64 {
        let t = self.active(now);
        if t <= 0.0 || now >= self.end() {
            return 0.0;
        }
        let h = 1e-4;
        (self.progress(now + h) - self.progress(now - h)) / (2.0 * h)
    }

    /// The speed of each component of a number-valued style at `now`, in its units per second;
    /// empty when the values aren't of that kind or it is at rest.
    fn velocity(&self, now: f64) -> Vec<f32> {
        let rate = self.rate(now);
        if rate == 0.0 || self.discrete {
            return Vec::new();
        }
        let (Some(from), Some(to)) = (
            self.from
                .as_ref()
                .and_then(|v| interp::components(self.prop, v)),
            interp::components(self.prop, &self.to),
        ) else {
            return Vec::new();
        };
        if from.len() != to.len() {
            return Vec::new();
        }
        from.iter()
            .zip(to.iter())
            .map(|(a, b)| ((b - a) * rate) as f32)
            .collect()
    }

    /// The value it shows at `now`, given its easing output `p = self.progress(now)`.
    pub fn current_at(&self, now: f64, p: f64) -> Option<StyleValue> {
        if self.discrete {
            return if p < 0.5 {
                self.from.clone()
            } else {
                Some(self.to.clone())
            };
        }
        if self.active(now) <= 0.0 {
            return self.from.clone();
        }
        // A layout property is the engine's own: where its easing puts it, a `calc()` between
        // a length and a percentage.
        if interp::is_layout(self.prop) {
            return interp::layout_mix(self.from.as_ref()?, &self.to, p);
        }
        // A number-valued style: its components where the easing puts them.
        let from = interp::components(self.prop, self.from.as_ref()?)?;
        let to = interp::components(self.prop, &self.to)?;
        if from.len() != to.len() {
            return None;
        }
        let mut at = [0.0; 4];
        for (i, (a, b)) in from.iter().zip(to.iter()).enumerate() {
            at[i] = a + (b - a) * p;
        }
        interp::from_components(self.prop, &at[..from.len()], &self.to)
    }

    /// The value it shows at `now`, where that is known for certain.
    pub fn current(&self, now: f64) -> Option<StyleValue> {
        self.current_at(now, self.progress(now))
    }

    /// Seconds after its delay at which a discrete transition flips: when its easing first
    /// reaches 50 % (CSS Transitions 2 §2.2).
    fn flip_after(&self) -> f64 {
        let steps = 2000;
        let reached = |t: f64| self.progress(self.created + self.delay + t) >= 0.5;
        let dt = self.duration / f64::from(steps);
        (1..=steps)
            .map(|i| f64::from(i) * dt)
            .find(|t| reached(*t))
            .unwrap_or(self.duration)
    }
}

/// What the host gets for one changed style.
#[derive(Clone, Debug, PartialEq)]
pub enum Decision {
    /// The new value at once. A running transition of the style is cancelled with it; the
    /// host is told with a `Cancel` record (a paint record alone leaves an animation be).
    Jump,
    /// The new value, animated: this record goes with its paint.
    Start(Transition),
    /// The new value later, at `at` seconds on the clock: a discrete transition's flip. Any
    /// value held for the style before is dropped.
    Hold { at: f64 },
    /// Nothing to send: the host already shows the new value (a discrete transition taken
    /// back before its flip). Any value held for the style is dropped.
    Nothing,
    /// Nothing to send: a running transition already animates (or waits to flip) to the new
    /// value. Any value held for the style is kept.
    Kept,
}

/// The running transitions of one node.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Transitions {
    pub running: Vec<Running>,
}

impl Transitions {
    pub fn is_empty(&self) -> bool {
        self.running.is_empty()
    }

    /// Forgets the transitions that have ended by `now`.
    pub fn prune(&mut self, now: f64) {
        self.running.retain(|r| now < r.end());
    }

    /// When the earliest running transition ends.
    pub fn next_end(&self) -> Option<f64> {
        self.running.iter().map(Running::end).reduce(f64::min)
    }

    fn take(&mut self, prop: StyleProp) -> Option<Running> {
        let i = self.running.iter().position(|r| r.prop == prop)?;
        Some(self.running.swap_remove(i))
    }

    /// A style of the node changed from `before` to `after` in a style change at `now`
    /// (§3, for one property). `declared`: the node's motion declarations after the change.
    pub fn change(
        &mut self,
        declared: Option<&Declared>,
        prop: StyleProp,
        before: &StyleValue,
        after: &StyleValue,
        now: f64,
    ) -> Decision {
        self.prune(now);
        let item = declared.and_then(|d| d.transition_for(prop));
        let Some(old) = self.take(prop) else {
            // No running transition: one starts when the values differ and interpolate (or
            // may flip), a transition-property matches and the combined duration is above 0.
            return match item {
                Some(item) if before != after => self.start(item, prop, Some(before), after, now),
                _ => Decision::Jump,
            };
        };
        // A running transition, and no transition-property matches any more: cancelled.
        let Some(item) = item else {
            return Self::stop(&old, after, now);
        };
        if old.to == *after {
            // Its end value is the new value: it goes on.
            self.running.push(old);
            return Decision::Kept;
        }
        let current = old.current(now);
        // Its current value is the new value: cancelled, with nothing to animate.
        if current.as_ref() == Some(after) {
            return Self::stop(&old, after, now);
        }
        if item.combined() <= 0.0 {
            return Self::stop(&old, after, now);
        }
        if old.reversing_from.as_ref() == Some(after) {
            // Reversing (§3.1): back to where the old one came from, in the share of the time
            // the old one had used.
            let factor = (old.progress(now) * old.factor + (1.0 - old.factor))
                .abs()
                .clamp(0.0, 1.0);
            let delay = if item.delay >= 0.0 {
                f64::from(item.delay)
            } else {
                factor * f64::from(item.delay)
            };
            let duration = f64::from(item.duration) * factor;
            return self.begin(
                item,
                prop,
                (current, &old.to),
                after,
                Some(old.to.clone()),
                factor,
                (delay / 1000.0, duration / 1000.0),
                old.velocity(now),
                now,
            );
        }
        // A new target in flight: from the current value.
        self.begin(
            item,
            prop,
            (current.clone(), &old.to),
            after,
            current,
            1.0,
            (
                f64::from(item.delay) / 1000.0,
                f64::from(item.duration) / 1000.0,
            ),
            old.velocity(now),
            now,
        )
    }

    /// A transition cancelled by a change to `after`: the host gets the value at once, unless
    /// it already shows it.
    fn stop(old: &Running, after: &StyleValue, now: f64) -> Decision {
        if old.discrete && old.current(now).as_ref() == Some(after) {
            Decision::Nothing
        } else {
            Decision::Jump
        }
    }

    /// A transition from rest (§3, the first case).
    fn start(
        &mut self,
        item: &TransitionItem,
        prop: StyleProp,
        before: Option<&StyleValue>,
        after: &StyleValue,
        now: f64,
    ) -> Decision {
        if item.combined() <= 0.0 {
            return Decision::Jump;
        }
        let Some(before) = before else {
            return Decision::Jump;
        };
        self.begin(
            item,
            prop,
            (Some(before.clone()), before),
            after,
            Some(before.clone()),
            1.0,
            (
                f64::from(item.delay) / 1000.0,
                f64::from(item.duration) / 1000.0,
            ),
            Vec::new(),
            now,
        )
    }

    /// Starts the transition of `prop` to `after` with this timing (`delay`, `duration` in
    /// seconds), continuous or discrete by what its values are. `from` is the start value when
    /// it is known; `like` is a value of the start value's shape (a start value in flight is
    /// between two values of one shape).
    #[allow(clippy::too_many_arguments)]
    fn begin(
        &mut self,
        item: &TransitionItem,
        prop: StyleProp,
        (from, like): (Option<StyleValue>, &StyleValue),
        after: &StyleValue,
        reversing_from: Option<StyleValue>,
        factor: f64,
        (delay, duration): (f64, f64),
        velocity: Vec<f32>,
        now: f64,
    ) -> Decision {
        let continuous = interp::interpolable(prop, from.as_ref().unwrap_or(like), after);
        if !continuous && !item.discrete {
            return Decision::Jump;
        }
        let mut running = Running {
            prop,
            created: now,
            delay,
            duration,
            eased_over: duration,
            easing: item.easing.clone(),
            from,
            to: after.clone(),
            reversing_from,
            factor,
            discrete: !continuous,
            v0: 0.0,
        };
        if !continuous {
            let at = now + delay + running.flip_after();
            self.running.push(running);
            return Decision::Hold { at };
        }
        let duration_ms = (duration * 1000.0) as f32;
        // A spring's start speed as a share of the distance per second, by its fastest
        // component (they share one curve).
        let share = match (&running.easing, &running.from) {
            (Easing::Spring(_), Some(from)) => {
                let d = interp::components(prop, from)
                    .zip(interp::components(prop, after))
                    .map(|(a, b)| {
                        a.iter()
                            .zip(b.iter())
                            .zip(&velocity)
                            .filter(|((a, b), _)| (*b - *a).abs() > 1e-9)
                            .map(|((a, b), v)| f64::from(*v) / (b - a))
                            .fold(0.0f64, |m, s| if s.abs() > m.abs() { s } else { m })
                    })
                    .unwrap_or(0.0);
                if d.is_finite() { d } else { 0.0 }
            }
            _ => 0.0,
        };
        let curve = crate::transition_curve(&running.easing, duration_ms, share);
        if let Curve::Spring { settle, .. } = &curve {
            running.duration = f64::from(*settle) / 1000.0;
            running.v0 = share;
        }
        self.running.push(running);
        Decision::Start(Transition {
            style: prop,
            duration: duration_ms,
            delay: (delay * 1000.0) as f32,
            curve,
            from: None,
            velocity: if matches!(item.easing, Easing::Spring(_)) {
                velocity
            } else {
                Vec::new()
            },
        })
    }

    /// After the changes of a style change: the running transitions of styles that no
    /// transition-property matches any more are cancelled (§3). `changed` are the styles
    /// [`Transitions::change`] already saw in this style change, sorted by `StyleProp::code()`.
    /// Returns the cancelled ones, each with the value the host must show if it doesn't yet
    /// (a discrete transition before its flip).
    pub fn unmatched(
        &mut self,
        declared: Option<&Declared>,
        changed: &[StyleProp],
        now: f64,
    ) -> Vec<(StyleProp, Option<StyleValue>)> {
        self.prune(now);
        debug_assert!(changed.windows(2).all(|w| w[0].code() <= w[1].code()));
        let mut out = Vec::new();
        self.running.retain(|r| {
            if changed
                .binary_search_by_key(&r.prop.code(), |p| p.code())
                .is_ok()
                || declared.is_some_and(|d| d.transition_for(r.prop).is_some())
            {
                return true;
            }
            let pending =
                (r.discrete && r.current(now).as_ref() != Some(&r.to)).then(|| r.to.clone());
            out.push((r.prop, pending));
            false
        });
        out
    }

    /// Forgets the transition of `prop`, if one runs, without a word to the host.
    pub fn forget(&mut self, prop: StyleProp) {
        self.running.retain(|r| r.prop != prop);
    }

    /// Every transition is cancelled (the node stops being rendered). Returns their styles.
    pub fn cancel_all(&mut self) -> Vec<StyleProp> {
        self.running.drain(..).map(|r| r.prop).collect()
    }
}

#[cfg(test)]
mod tests {
    use css_schema::{Style, TransitionTarget};

    use super::*;

    const OPACITY: StyleProp = StyleProp::Opacity;

    fn n(v: f32) -> StyleValue {
        StyleValue::Number(v)
    }

    fn declared(prop: StyleProp, duration: f32, delay: f32, easing: Easing) -> Declared {
        Declared::of(&[
            Style::TransitionProperty(vec![TransitionTarget::Prop(prop)]),
            Style::TransitionDuration(vec![duration]),
            Style::TransitionDelay(vec![delay]),
            Style::TransitionTimingFunction(vec![easing]),
        ])
        .unwrap()
    }

    fn started(d: Decision) -> Transition {
        match d {
            Decision::Start(t) => t,
            other => panic!("expected a start, got {other:?}"),
        }
    }

    #[test]
    fn a_change_with_a_matching_transition_starts_one() {
        let d = declared(OPACITY, 200.0, 50.0, Easing::Linear);
        let mut t = Transitions::default();
        let s = started(t.change(Some(&d), OPACITY, &n(1.0), &n(0.0), 10.0));
        assert_eq!(
            (s.style, s.duration, s.delay, s.from, s.velocity.len()),
            (OPACITY, 200.0, 50.0, None, 0)
        );
        assert_eq!(s.curve, Curve::Cubic([0.0, 0.0, 1.0, 1.0]));
        let r = &t.running[0];
        assert_eq!(
            (r.created, r.delay, r.duration, r.factor),
            (10.0, 0.05, 0.2, 1.0)
        );
        assert_eq!(r.end(), 10.25);
        assert_eq!(r.from, Some(n(1.0)));
        assert_eq!(r.reversing_from, Some(n(1.0)));
    }

    #[test]
    fn no_transition_without_a_match_a_time_or_a_difference() {
        let mut t = Transitions::default();
        // Nothing declared.
        assert_eq!(
            t.change(None, OPACITY, &n(1.0), &n(0.0), 0.0),
            Decision::Jump
        );
        // Another property named.
        let other = declared(StyleProp::Transform, 200.0, 0.0, Easing::Ease);
        assert_eq!(
            t.change(Some(&other), OPACITY, &n(1.0), &n(0.0), 0.0),
            Decision::Jump
        );
        // The item of this property has no time (`all 1s, opacity 0s`).
        let zero = Declared::of(&[
            Style::TransitionProperty(vec![TransitionTarget::All, TransitionTarget::Prop(OPACITY)]),
            Style::TransitionDuration(vec![1000.0, 0.0]),
        ])
        .unwrap();
        assert_eq!(
            t.change(Some(&zero), OPACITY, &n(1.0), &n(0.0), 0.0),
            Decision::Jump
        );
        // The same value.
        let d = declared(OPACITY, 200.0, 0.0, Easing::Ease);
        assert_eq!(
            t.change(Some(&d), OPACITY, &n(1.0), &n(1.0), 0.0),
            Decision::Jump
        );
        assert!(t.is_empty());
    }

    #[test]
    fn a_keyword_value_jumps_unless_discrete_is_allowed() {
        let k = StyleValue::Keyword;
        let prop = StyleProp::MixBlendMode;
        let mut t = Transitions::default();
        let d = declared(prop, 200.0, 100.0, Easing::Ease);
        assert_eq!(t.change(Some(&d), prop, &k(0), &k(1), 0.0), Decision::Jump);
        assert!(t.is_empty());
        let allow = |easing: Easing| {
            Declared::of(&[
                Style::TransitionProperty(vec![TransitionTarget::Prop(prop)]),
                Style::TransitionDuration(vec![200.0]),
                Style::TransitionDelay(vec![100.0]),
                Style::TransitionTimingFunction(vec![easing]),
                Style::TransitionBehavior(vec![true]),
            ])
            .unwrap()
        };
        // The flip is when the easing reaches 50 %: half of the duration for `linear`, after
        // the delay.
        let Decision::Hold { at } = t.change(Some(&allow(Easing::Linear)), prop, &k(0), &k(1), 1.0)
        else {
            panic!("a flip")
        };
        assert!((at - 1.2).abs() < 1e-3);
        assert!(t.running[0].discrete);
        // `ease` is at 50 % sooner.
        let mut t = Transitions::default();
        let Decision::Hold { at } = t.change(Some(&allow(Easing::Ease)), prop, &k(0), &k(1), 1.0)
        else {
            panic!("a flip")
        };
        let x = (at - 1.1) / 0.2;
        assert!(x < 0.4 && (easing::ease(&Easing::Ease, x) - 0.5).abs() < 0.01);
        // `step-end` only at the end.
        let mut t = Transitions::default();
        let step_end = Easing::Steps(1, css_schema::StepPosition::JumpEnd);
        let Decision::Hold { at } = t.change(Some(&allow(step_end)), prop, &k(0), &k(1), 1.0)
        else {
            panic!("a flip")
        };
        assert!((at - 1.3).abs() < 1e-9);
    }

    #[test]
    fn a_discrete_transition_taken_back() {
        let k = StyleValue::Keyword;
        let prop = StyleProp::MixBlendMode;
        let allow = Declared::of(&[
            Style::TransitionProperty(vec![TransitionTarget::Prop(prop)]),
            Style::TransitionDuration(vec![200.0]),
            Style::TransitionTimingFunction(vec![Easing::Linear]),
            Style::TransitionBehavior(vec![true]),
        ])
        .unwrap();
        // Before the flip the host still shows the old value: going back sends nothing.
        let mut t = Transitions::default();
        assert!(matches!(
            t.change(Some(&allow), prop, &k(0), &k(1), 0.0),
            Decision::Hold { at } if (at - 0.1).abs() < 1e-3
        ));
        assert_eq!(
            t.change(Some(&allow), prop, &k(1), &k(0), 0.05),
            Decision::Nothing
        );
        assert!(t.is_empty());
        // After the flip it reverses, in the share of the time the first one had used (75 %).
        let mut t = Transitions::default();
        t.change(Some(&allow), prop, &k(0), &k(1), 0.0);
        let Decision::Hold { at } = t.change(Some(&allow), prop, &k(1), &k(0), 0.15) else {
            panic!("a flip back")
        };
        assert!((t.running[0].factor - 0.75).abs() < 1e-9);
        assert!((at - (0.15 + 0.2 * 0.75 / 2.0)).abs() < 1e-3);
    }

    #[test]
    fn a_new_target_in_flight_starts_from_the_screen() {
        let d = declared(OPACITY, 1000.0, 0.0, Easing::Linear);
        let mut t = Transitions::default();
        t.change(Some(&d), OPACITY, &n(0.0), &n(1.0), 0.0);
        // At 40 %: a third value. Full duration, nothing reversed.
        let s = started(t.change(Some(&d), OPACITY, &n(1.0), &n(0.5), 0.4));
        assert_eq!((s.duration, s.delay), (1000.0, 0.0));
        assert_eq!(t.running.len(), 1);
        // An opacity in flight is where its easing puts it.
        let r = &t.running[0];
        assert_eq!((r.to.clone(), r.factor), (n(0.5), 1.0));
        let Some(StyleValue::Number(from)) = r.from else {
            panic!("a known start")
        };
        assert!((from - 0.4).abs() < 1e-6);
        assert_eq!(r.reversing_from, r.from);
        // A color in flight is not known: the host has it on screen.
        let bg = StyleProp::BackgroundColor;
        let c = |r: u8| StyleValue::Rgba {
            r,
            g: 0,
            b: 0,
            a: 255,
        };
        let d = declared(bg, 1000.0, 0.0, Easing::Linear);
        let mut t = Transitions::default();
        t.change(Some(&d), bg, &c(0), &c(200), 0.0);
        started(t.change(Some(&d), bg, &c(200), &c(100), 0.4));
        assert_eq!(t.running[0].from, None);
        assert_eq!(t.running[0].reversing_from, None);
    }

    #[test]
    fn reversing_shortens_the_way_back() {
        // CSS Transitions 1 §3.1: back after 40 % of a linear second takes 400 ms.
        let d = declared(OPACITY, 1000.0, 0.0, Easing::Linear);
        let mut t = Transitions::default();
        t.change(Some(&d), OPACITY, &n(0.0), &n(1.0), 0.0);
        let back = started(t.change(Some(&d), OPACITY, &n(1.0), &n(0.0), 0.4));
        assert!((back.duration - 400.0).abs() < 1e-3);
        assert_eq!(back.delay, 0.0);
        let r = &t.running[0];
        assert!((r.factor - 0.4).abs() < 1e-9);
        assert_eq!(r.reversing_from, Some(n(1.0)));
        // Forward again after half of the way back (200 ms): it had covered 0.5 × 0.4 of the
        // way back and 0.6 was never left: factor 0.5 × 0.4 + 0.6 = 0.8.
        let again = started(t.change(Some(&d), OPACITY, &n(0.0), &n(1.0), 0.6));
        assert!((again.duration - 800.0).abs() < 1e-2);
        assert!((t.running[0].factor - 0.8).abs() < 1e-6);
    }

    #[test]
    fn reversing_scales_a_negative_delay_only() {
        let d = declared(OPACITY, 1000.0, -200.0, Easing::Linear);
        let mut t = Transitions::default();
        // Starts 200 ms in.
        let s = started(t.change(Some(&d), OPACITY, &n(0.0), &n(1.0), 0.0));
        assert_eq!(s.delay, -200.0);
        // 300 ms later it is at 50 %: the way back takes 500 ms and starts 100 ms in.
        let back = started(t.change(Some(&d), OPACITY, &n(1.0), &n(0.0), 0.3));
        assert!((back.duration - 500.0).abs() < 1e-2);
        assert!((back.delay + 100.0).abs() < 1e-2);
        // A positive delay is kept whole.
        let d = declared(OPACITY, 1000.0, 300.0, Easing::Linear);
        let mut t = Transitions::default();
        t.change(Some(&d), OPACITY, &n(0.0), &n(1.0), 0.0);
        let back = started(t.change(Some(&d), OPACITY, &n(1.0), &n(0.0), 0.8));
        assert_eq!(back.delay, 300.0);
        assert!((back.duration - 500.0).abs() < 1e-2);
    }

    #[test]
    fn going_back_during_the_delay_cancels() {
        // The view still shows the start value: there is nothing to animate back.
        let d = declared(OPACITY, 1000.0, 500.0, Easing::Linear);
        let mut t = Transitions::default();
        t.change(Some(&d), OPACITY, &n(0.0), &n(1.0), 0.0);
        assert_eq!(
            t.change(Some(&d), OPACITY, &n(1.0), &n(0.0), 0.3),
            Decision::Jump
        );
        assert!(t.is_empty());
    }

    #[test]
    fn a_transition_property_that_no_longer_matches_cancels() {
        let d = declared(OPACITY, 1000.0, 0.0, Easing::Linear);
        let other = declared(StyleProp::Transform, 1000.0, 0.0, Easing::Linear);
        // With a change of the value: the value at once.
        let mut t = Transitions::default();
        t.change(Some(&d), OPACITY, &n(0.0), &n(1.0), 0.0);
        assert_eq!(
            t.change(Some(&other), OPACITY, &n(1.0), &n(0.5), 0.2),
            Decision::Jump
        );
        assert!(t.is_empty());
        // Without one: `unmatched` names it.
        let mut t = Transitions::default();
        t.change(Some(&d), OPACITY, &n(0.0), &n(1.0), 0.0);
        assert_eq!(t.unmatched(Some(&d), &[], 0.2), []);
        assert_eq!(t.unmatched(Some(&other), &[], 0.2), [(OPACITY, None)]);
        assert!(t.is_empty());
        // And with nothing declared at all.
        let mut t = Transitions::default();
        t.change(Some(&d), OPACITY, &n(0.0), &n(1.0), 0.0);
        assert_eq!(t.unmatched(None, &[], 0.2), [(OPACITY, None)]);
    }

    #[test]
    fn a_finished_transition_is_forgotten() {
        let d = declared(OPACITY, 200.0, 0.0, Easing::Linear);
        let mut t = Transitions::default();
        t.change(Some(&d), OPACITY, &n(0.0), &n(1.0), 0.0);
        assert_eq!(t.next_end(), Some(0.2));
        // After its end a change back is a fresh transition of the whole duration.
        let back = started(t.change(Some(&d), OPACITY, &n(1.0), &n(0.0), 0.5));
        assert_eq!(back.duration, 200.0);
        assert_eq!(t.running[0].factor, 1.0);
        t.prune(1.0);
        assert!(t.is_empty());
    }

    #[test]
    fn the_same_end_value_keeps_the_transition() {
        // Another style changed; this one's target is what it already animates to.
        let d = declared(OPACITY, 1000.0, 0.0, Easing::Linear);
        let mut t = Transitions::default();
        t.change(Some(&d), OPACITY, &n(0.0), &n(1.0), 0.0);
        let before = t.clone();
        assert_eq!(
            t.change(Some(&d), OPACITY, &n(1.0), &n(1.0), 0.3),
            Decision::Kept
        );
        assert_eq!(t, before);
    }

    #[test]
    fn a_spring_runs_until_it_settles_and_keeps_its_speed() {
        let prop = StyleProp::Translate;
        let at = |x: f32| {
            StyleValue::Transform3(std::sync::Arc::from([
                css_paint::value::Transform3Fn::Translate(x, 0.0, 0.0),
            ]))
        };
        let d = declared(prop, 500.0, 0.0, Easing::Spring(0.3));
        let mut t = Transitions::default();
        let s = started(t.change(Some(&d), prop, &at(0.0), &at(100.0), 0.0));
        let Curve::Spring { settle, .. } = s.curve else {
            panic!("a spring")
        };
        assert_eq!(s.duration, 500.0);
        assert!(settle > 500.0);
        assert!((t.running[0].duration - f64::from(settle) / 1000.0).abs() < 1e-6);
        assert!(s.velocity.is_empty());
        // A new target while it moves right: the speed is handed over, in pt per second, and
        // again at the next one (the position in flight is known for a simple translate).
        let s = started(t.change(Some(&d), prop, &at(100.0), &at(300.0), 0.1));
        assert_eq!(s.velocity.len(), 3);
        assert!(s.velocity[0] > 50.0 && s.velocity[1] == 0.0);
        assert!(t.running[0].v0 > 0.0);
        let s = started(t.change(Some(&d), prop, &at(300.0), &at(0.0), 0.2));
        assert!(
            s.velocity[0] > 50.0,
            "still moving right when it turns back"
        );
        // From a transition still in its delay the start is known, and at rest.
        let delayed = declared(prop, 500.0, 200.0, Easing::Spring(0.3));
        let mut t = Transitions::default();
        t.change(Some(&delayed), prop, &at(0.0), &at(100.0), 0.0);
        let s = started(t.change(Some(&delayed), prop, &at(100.0), &at(300.0), 0.1));
        assert!(s.velocity.is_empty());
    }

    #[test]
    fn a_spring_takes_over_the_speed_of_a_known_transition() {
        let d = declared(OPACITY, 400.0, 0.0, Easing::Linear);
        let spring = declared(OPACITY, 400.0, 0.0, Easing::Spring(0.0));
        let mut t = Transitions::default();
        t.change(Some(&d), OPACITY, &n(0.0), &n(1.0), 0.0);
        // The first transition's start is known, so its speed is: 1 / 0.4 s = 2.5 per second.
        let s = started(t.change(Some(&spring), OPACITY, &n(1.0), &n(0.2), 0.2));
        assert_eq!(s.velocity.len(), 1);
        assert!((s.velocity[0] - 2.5).abs() < 1e-2);
        // It moves away from the new target: the spring starts against its way.
        assert!(t.running[0].v0 < 0.0);
        // A cubic easing starts at rest, as CSS says.
        let mut t = Transitions::default();
        t.change(Some(&d), OPACITY, &n(0.0), &n(1.0), 0.0);
        let s = started(t.change(Some(&d), OPACITY, &n(1.0), &n(0.2), 0.2));
        assert!(s.velocity.is_empty());
        // A new target that is exactly where it is: nothing to animate (§3, the current value
        // equals the after-change value).
        let mut t = Transitions::default();
        t.change(Some(&d), OPACITY, &n(0.0), &n(1.0), 0.0);
        assert_eq!(
            t.change(Some(&d), OPACITY, &n(1.0), &n(0.5), 0.2),
            Decision::Jump
        );
    }

    #[test]
    fn a_spring_keeps_the_speed_of_a_length_and_of_a_percentage() {
        use css_paint::value::LengthValue as L;
        let pt = |v: f32| StyleValue::Lengths(std::sync::Arc::from([L::Pt(v)]));
        let pc = |v: f32| StyleValue::Lengths(std::sync::Arc::from([L::Percent(v)]));
        let d = declared(StyleProp::Width, 500.0, 0.0, Easing::Spring(0.2));
        let mut t = Transitions::default();
        started(t.change(Some(&d), StyleProp::Width, &pt(0.0), &pt(100.0), 0.0));
        // Retargeted in flight to a percentage: the new one starts from a length on the way,
        // with the speed of both components (the percentage's is 0: it had none).
        let next = started(t.change(Some(&d), StyleProp::Width, &pt(100.0), &pc(0.5), 0.1));
        assert_eq!(next.velocity.len(), 2);
        assert!(next.velocity[0] > 0.0 && next.velocity[1] == 0.0);
        // On its way it is a mix of the two (the length still moving on at first: the spring
        // takes its speed over), and it ends at the percentage.
        let now = t.running[0].current(0.3).unwrap();
        let (length, fraction) = interp::linear(&now).unwrap();
        assert!(length > 0.0 && fraction != 0.0 && fraction < 0.5, "{now:?}");
        let end = t.running[0].end();
        let (length, fraction) = interp::linear(&t.running[0].current(end).unwrap()).unwrap();
        assert!(length.abs() < 0.5 && (fraction - 0.5).abs() < 0.005);
    }

    #[test]
    fn everything_cancels_at_once() {
        let d = Declared::of(&[
            Style::TransitionProperty(vec![TransitionTarget::All]),
            Style::TransitionDuration(vec![300.0]),
        ])
        .unwrap();
        let mut t = Transitions::default();
        t.change(Some(&d), OPACITY, &n(0.0), &n(1.0), 0.0);
        t.change(Some(&d), StyleProp::OutlineOffset, &n(0.0), &n(4.0), 0.0);
        let mut cancelled = t.cancel_all();
        cancelled.sort_by_key(|p| p.code());
        assert_eq!(cancelled, [OPACITY, StyleProp::OutlineOffset]);
        assert!(t.is_empty());
    }
}
