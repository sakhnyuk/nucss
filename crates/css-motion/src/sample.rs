//! A keyframe animation at a moment: where it is in its time, and where a style is between its
//! key frames (CSS Animations 1 §3, with the timing model of Web Animations 1 §4.5–4.8, which
//! CSS Animations defers to).
//!
//! A host's compositor needs none of this: it plays the key frames it was given. The engine
//! needs it for what no compositor animates — layout properties and text metrics, which it
//! steps itself at every frame — and a second host will need it for the same.

use css_schema::motion::{AnimationDirection, FillMode};

use crate::decl::AnimationItem;
use crate::easing;
use crate::wire::{Curve, Frame};

/// The part of its time an animation is in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// Its delay hasn't passed.
    Before,
    Active,
    /// Its last iteration is over.
    After,
}

/// Where an animation is at a moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct At {
    pub phase: Phase,
    /// The iteration it is in, from 0.
    pub iteration: f64,
    /// How far through one run of the key frames it is, 0 … 1, after the direction: what the
    /// key frames are sampled at. `None`: the animation has no effect now (before its delay
    /// without a backwards fill, after its end without a forwards fill), and its styles show
    /// their own values.
    pub progress: Option<f64>,
}

/// Relative tolerance for phase boundaries and integer iteration counts, so decimal durations
/// like `100ms * 3` do not miss `0.3s` by one ULP.
fn time_tol(v: f64) -> f64 {
    1e-9 * v.abs().max(1.0)
}

/// Where the animation of `item` is `elapsed` seconds after it started (its delay included;
/// frozen while it is paused, which is the caller's to keep).
pub fn at(item: &AnimationItem, elapsed: f64) -> At {
    let delay = f64::from(item.delay) / 1000.0;
    let duration = (f64::from(item.duration) / 1000.0).max(0.0);
    let iterations = if item.iterations < 0.0 {
        f64::INFINITY
    } else {
        f64::from(item.iterations)
    };
    // Web Animations: the active duration is the iteration duration times the count, and 0
    // when either is 0.
    let active = if duration == 0.0 || iterations == 0.0 {
        0.0
    } else {
        duration * iterations
    };
    let end = delay + active;
    let phase = if elapsed < delay - time_tol(delay) {
        Phase::Before
    } else if end.is_finite() && elapsed >= end - time_tol(end) {
        Phase::After
    } else {
        Phase::Active
    };
    let fills = |back: bool| {
        matches!(
            (item.fill, back),
            (FillMode::Both, _) | (FillMode::Backwards, true) | (FillMode::Forwards, false)
        )
    };
    // The active time: how long it has been in its iterations, held at an end by a fill.
    let time = match phase {
        Phase::Before => fills(true).then_some(0.0),
        Phase::Active => Some((elapsed - delay).max(0.0)),
        Phase::After => fills(false).then_some(active),
    };
    let Some(time) = time else {
        return At {
            phase,
            iteration: 0.0,
            progress: None,
        };
    };
    // The overall progress, in iterations.
    let overall = if duration == 0.0 {
        if phase == Phase::Before {
            0.0
        } else {
            iterations
        }
    } else {
        time / duration
    };
    // At the end of the last iteration it is at that iteration's end, not at the start of one
    // more.
    let rounded = overall.round();
    let whole =
        overall.is_finite() && (overall - rounded).abs() <= 1e-9 * rounded.abs().max(1.0);
    let (iteration, simple) = if !overall.is_finite() {
        // An infinite count of iterations of no length: Web Animations takes the first.
        (0.0, 1.0)
    } else if whole && rounded > 0.0 && phase == Phase::After {
        (rounded - 1.0, 1.0)
    } else if whole {
        (rounded, 0.0)
    } else {
        (overall.floor(), overall - overall.floor())
    };
    let odd = iteration % 2.0 == 1.0;
    let backward = match item.direction {
        AnimationDirection::Reverse => true,
        AnimationDirection::Alternate => odd,
        AnimationDirection::AlternateReverse => !odd,
        // `normal`, and a code this version doesn't know.
        _ => false,
    };
    At {
        phase,
        iteration,
        progress: Some(if backward { 1.0 - simple } else { simple }),
    }
}

/// Seconds from `elapsed` until the animation's phase changes: until its delay is over, or
/// until its last iteration ends. `None` after its end, and in the iterations of an infinite
/// one.
pub fn until_phase_change(item: &AnimationItem, elapsed: f64) -> Option<f64> {
    let delay = f64::from(item.delay) / 1000.0;
    if elapsed < delay - time_tol(delay) {
        return Some(delay - elapsed);
    }
    let end = crate::animations::active_end(item)?;
    (elapsed < end - time_tol(end)).then_some(end - elapsed)
}

/// The output of a segment's easing at `t` (0 … 1) of the segment.
pub fn curve(curve: &Curve, t: f64) -> f64 {
    match curve {
        // `linear`, exactly (the solver of a cubic gives it within its tolerance).
        Curve::Cubic([x1, y1, x2, y2]) if x1 == y1 && x2 == y2 => t,
        // A cubic's ends are its ends.
        Curve::Cubic(_) if t <= 0.0 => 0.0,
        Curve::Cubic(_) if t >= 1.0 => 1.0,
        Curve::Cubic([x1, y1, x2, y2]) => easing::cubic_bezier(
            f64::from(*x1),
            f64::from(*y1),
            f64::from(*x2),
            f64::from(*y2),
            t,
        ),
        Curve::Steps(n, position) => easing::steps(*n, *position, t),
        Curve::Points(points) => easing::linear_points(points, t),
        // A spring is no easing of a keyframe segment (it goes out as points): linear.
        Curve::Spring { .. } => t,
    }
}

/// Where `progress` (0 … 1) is among key `frames` (ascending offset, each with the easing of
/// the segment that starts there): the frame it comes from, the frame it goes to, and the eased
/// share of the way between them. At or after the last frame both are the last and the share is
/// 1; of several frames at one offset the last counts. `None` without frames.
pub fn segment(frames: &[Frame], progress: f64) -> Option<(usize, usize, f64)> {
    let last = frames.len().checked_sub(1)?;
    // The last frame at or before the progress.
    let from = frames
        .partition_point(|f| f64::from(f.offset) <= progress)
        .saturating_sub(1);
    if from == last {
        return Some((last, last, 1.0));
    }
    let a = &frames[from];
    let b = frames[from + 1].offset;
    let span = f64::from(b) - f64::from(a.offset);
    let t = if span > 0.0 {
        ((progress - f64::from(a.offset)) / span).clamp(0.0, 1.0)
    } else {
        1.0
    };
    Some((from, from + 1, curve(&a.curve, t)))
}

#[cfg(test)]
mod tests {
    use css_schema::motion::Composition;
    use css_schema::{Easing, StepPosition};

    use super::*;

    fn item(duration: f32, delay: f32, iterations: f32) -> AnimationItem {
        AnimationItem {
            name: "a".to_owned(),
            duration,
            delay,
            iterations,
            direction: AnimationDirection::Normal,
            fill: FillMode::None,
            paused: false,
            easing: Easing::Linear,
            composition: Composition::Replace,
        }
    }

    fn p(item: &AnimationItem, elapsed: f64) -> Option<f64> {
        at(item, elapsed).progress.map(|p| (p * 1e9).round() / 1e9)
    }

    #[test]
    fn one_iteration_from_its_start_to_its_end() {
        let i = item(1000.0, 0.0, 1.0);
        assert_eq!(
            at(&i, 0.0),
            At {
                phase: Phase::Active,
                iteration: 0.0,
                progress: Some(0.0)
            }
        );
        assert_eq!(p(&i, 0.25), Some(0.25));
        assert_eq!(p(&i, 0.999), Some(0.999));
        // Over, and without a fill it has no effect.
        assert_eq!(at(&i, 1.0).phase, Phase::After);
        assert_eq!(p(&i, 1.0), None);
        assert_eq!(p(&i, 5.0), None);
    }

    #[test]
    fn the_delay_and_the_fill_modes() {
        let mut i = item(1000.0, 500.0, 1.0);
        // During the delay: nothing, unless it fills backwards.
        assert_eq!(at(&i, 0.2).phase, Phase::Before);
        assert_eq!(p(&i, 0.2), None);
        assert_eq!(p(&i, 0.75), Some(0.25));
        assert_eq!(p(&i, 1.5), None);
        i.fill = FillMode::Backwards;
        assert_eq!(p(&i, 0.2), Some(0.0));
        assert_eq!(p(&i, 1.5), None);
        i.fill = FillMode::Forwards;
        assert_eq!(p(&i, 0.2), None);
        // At its end: the end of its last iteration, not the start of another.
        assert_eq!(p(&i, 1.5), Some(1.0));
        assert_eq!(at(&i, 9.0).iteration, 0.0);
        i.fill = FillMode::Both;
        assert_eq!((p(&i, 0.2), p(&i, 9.0)), (Some(0.0), Some(1.0)));
        // A negative delay starts it that far in.
        let n = item(1000.0, -400.0, 1.0);
        assert_eq!(p(&n, 0.0), Some(0.4));
        assert_eq!(p(&n, 0.6), None);
    }

    #[test]
    fn iterations_whole_fractional_and_infinite() {
        let mut i = item(1000.0, 0.0, 3.0);
        assert_eq!(at(&i, 1.25).iteration, 1.0);
        assert_eq!(p(&i, 1.25), Some(0.25));
        assert_eq!(p(&i, 2.75), Some(0.75));
        assert_eq!(p(&i, 3.0), None);
        // Two and a half: it ends half way, and a forwards fill holds it there.
        i.iterations = 2.5;
        i.fill = FillMode::Forwards;
        assert_eq!(p(&i, 2.25), Some(0.25));
        assert_eq!(at(&i, 2.5).phase, Phase::After);
        assert_eq!(p(&i, 9.0), Some(0.5));
        assert_eq!(at(&i, 9.0).iteration, 2.0);
        // Infinite: never over.
        i.iterations = -1.0;
        assert_eq!(at(&i, 1000.25).phase, Phase::Active);
        assert_eq!(p(&i, 1000.25), Some(0.25));
        // No iteration at all: over at once; a forwards fill shows its start.
        i.iterations = 0.0;
        assert_eq!(at(&i, 0.0).phase, Phase::After);
        assert_eq!(p(&i, 0.0), Some(0.0));
    }

    #[test]
    fn the_four_directions_over_three_iterations() {
        let mut i = item(1000.0, 0.0, 3.0);
        i.fill = FillMode::Forwards;
        let run = |i: &AnimationItem| [p(i, 0.25), p(i, 1.25), p(i, 2.25), p(i, 3.0)];
        assert_eq!(run(&i), [Some(0.25), Some(0.25), Some(0.25), Some(1.0)]);
        i.direction = AnimationDirection::Reverse;
        assert_eq!(run(&i), [Some(0.75), Some(0.75), Some(0.75), Some(0.0)]);
        // Alternate: forward, back, forward; it ends at the end of a forward one.
        i.direction = AnimationDirection::Alternate;
        assert_eq!(run(&i), [Some(0.25), Some(0.75), Some(0.25), Some(1.0)]);
        i.direction = AnimationDirection::AlternateReverse;
        assert_eq!(run(&i), [Some(0.75), Some(0.25), Some(0.75), Some(0.0)]);
        // An even count of alternating iterations ends where it started.
        i.direction = AnimationDirection::Alternate;
        i.iterations = 2.0;
        assert_eq!(p(&i, 2.0), Some(0.0));
    }

    #[test]
    fn an_animation_of_no_length() {
        // Its iterations take no time: it is over as its delay ends, and a fill shows an end.
        let mut i = item(0.0, 300.0, 1.0);
        assert_eq!(at(&i, 0.1).phase, Phase::Before);
        assert_eq!(at(&i, 0.3).phase, Phase::After);
        assert_eq!(p(&i, 0.3), None);
        i.fill = FillMode::Both;
        assert_eq!(p(&i, 0.1), Some(0.0));
        assert_eq!(p(&i, 0.3), Some(1.0));
    }

    #[test]
    fn until_the_phase_changes() {
        let i = item(1000.0, 500.0, 2.0);
        assert_eq!(until_phase_change(&i, 0.2), Some(0.3));
        assert_eq!(until_phase_change(&i, 1.0), Some(1.5));
        assert_eq!(until_phase_change(&i, 2.5), None);
        let forever = item(1000.0, 500.0, -1.0);
        assert_eq!(until_phase_change(&forever, 0.0), Some(0.5));
        assert_eq!(until_phase_change(&forever, 7.0), None);
    }

    #[test]
    fn decimal_duration_boundary_reaches_after() {
        // `0.1 * 3.0 == 0.30000000000000004 > 0.3` in IEEE-754 f64.
        let mut i = item(100.0, 0.0, 3.0);
        assert_eq!(at(&i, 0.3).phase, Phase::After);
        assert_eq!(at(&i, 0.3).progress, None);
        assert_eq!(until_phase_change(&i, 0.3), None);
        // With forwards fill, ends at iteration 2, progress 1.0 (not iteration 3, progress 0).
        i.fill = FillMode::Forwards;
        i.direction = AnimationDirection::Alternate;
        let end = at(&i, 0.3);
        assert_eq!(end.phase, Phase::After);
        assert_eq!(end.iteration, 2.0);
        assert_eq!(end.progress, Some(1.0));
    }

    const LINEAR: Curve = Curve::Cubic([0.0, 0.0, 1.0, 1.0]);

    fn frame(offset: f32, curve: Curve) -> Frame {
        Frame {
            offset,
            curve,
            value: None,
        }
    }

    #[test]
    fn the_segment_of_a_progress() {
        let frames = [
            frame(0.0, LINEAR),
            frame(0.5, LINEAR),
            frame(1.0, LINEAR),
        ];
        assert_eq!(segment(&frames, 0.0), Some((0, 1, 0.0)));
        assert_eq!(segment(&frames, 0.25), Some((0, 1, 0.5)));
        // At a frame: the segment that starts there.
        assert_eq!(segment(&frames, 0.5), Some((1, 2, 0.0)));
        assert_eq!(segment(&frames, 0.875), Some((1, 2, 0.75)));
        assert_eq!(segment(&frames, 1.0), Some((2, 2, 1.0)));
        assert_eq!(segment(&[], 0.5), None);
        // One frame is where it is.
        assert_eq!(segment(&[frame(0.0, LINEAR)], 0.7), Some((0, 0, 1.0)));
        // Before the first frame and after the last frame.
        let inner = [frame(0.2, LINEAR), frame(0.6, LINEAR)];
        assert_eq!(segment(&inner, 0.0), Some((0, 1, 0.0)));
        assert_eq!(segment(&inner, 0.9), Some((1, 1, 1.0)));
    }

    #[test]
    fn a_segment_has_its_own_easing() {
        let steps = Curve::Steps(4, StepPosition::JumpEnd);
        let ease_in = Curve::Cubic([0.42, 0.0, 1.0, 1.0]);
        let frames = [
            frame(0.0, steps),
            frame(0.5, ease_in),
            frame(1.0, LINEAR),
        ];
        // Four steps over the first half: a jump at every eighth.
        assert_eq!(segment(&frames, 0.12), Some((0, 1, 0.0)));
        assert_eq!(segment(&frames, 0.13), Some((0, 1, 0.25)));
        assert_eq!(segment(&frames, 0.49), Some((0, 1, 0.75)));
        // The second half eases in: behind a linear one in its middle.
        let (_, _, eased) = segment(&frames, 0.75).unwrap();
        assert!(eased > 0.2 && eased < 0.4, "{eased}");
        // `linear()` points.
        let points = Curve::Points(vec![
            css_schema::LinearPoint {
                input: 0.0,
                output: 0.0,
            },
            css_schema::LinearPoint {
                input: 0.5,
                output: 1.0,
            },
            css_schema::LinearPoint {
                input: 1.0,
                output: 0.5,
            },
        ]);
        assert_eq!(curve(&points, 0.25), 0.5);
        assert_eq!(curve(&points, 0.75), 0.75);
    }

    #[test]
    fn frames_at_one_offset_jump() {
        // 0%, 50%, 50%, 100%: at the middle the later of the two counts.
        let frames = [
            frame(0.0, LINEAR),
            frame(0.5, LINEAR),
            frame(0.5, LINEAR),
            frame(1.0, LINEAR),
        ];
        let (from, to, share) = segment(&frames, 0.499).unwrap();
        assert_eq!((from, to), (0, 1));
        assert!((share - 0.998).abs() < 1e-9);
        assert_eq!(segment(&frames, 0.5), Some((2, 3, 0.0)));
    }
}
