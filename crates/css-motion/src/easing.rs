//! Easing functions and the spring of `-nuc-spring()`, in closed form: what the engine
//! evaluates to know how far a transition is (reversing, CSS Transitions 1 §3.1), to step the
//! properties it animates itself (layout), to give a spring its settle time and its start
//! velocity, and to turn a spring segment of a keyframe animation into `linear()` points.
//!
//! Times in seconds.

use std::f64::consts::PI;

use css_schema::{Easing, LinearPoint, StepPosition};

/// A spring by Apple's two numbers: the perceptual duration and the bounce, −1 … 1
/// (`UISpringTimingParameters(duration:bounce:)`). Mass 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spring {
    pub duration: f64,
    pub bounce: f64,
}

impl Spring {
    pub const fn new(duration: f64, bounce: f64) -> Self {
        Self { duration, bounce }
    }

    /// ω₀ = 2π / duration.
    pub fn omega(self) -> f64 {
        2.0 * PI / self.duration.max(1e-3)
    }

    /// ζ: 1 − bounce for a bounce ≥ 0, 1 / (1 + bounce) below.
    pub fn damping_ratio(self) -> f64 {
        let b = self.bounce.clamp(-0.99, 0.99);
        if b >= 0.0 { 1.0 - b } else { 1.0 / (1.0 + b) }
    }

    /// Stiffness ω₀² (Core Animation's and Android's, for mass 1).
    pub fn stiffness(self) -> f64 {
        self.omega().powi(2)
    }

    /// Damping 2ζω₀ (Core Animation's `damping` for mass 1).
    pub fn damping(self) -> f64 {
        2.0 * self.damping_ratio() * self.omega()
    }

    /// The displacement from the target `t` s after the start, from `x0` with velocity `v0`.
    pub fn displacement(self, x0: f64, v0: f64, t: f64) -> f64 {
        let t = t.max(0.0);
        let w = self.omega();
        let z = self.damping_ratio();
        if (z - 1.0).abs() < 1e-6 {
            (-w * t).exp() * (x0 + (v0 + w * x0) * t)
        } else if z < 1.0 {
            let wd = w * (1.0 - z * z).sqrt();
            (-z * w * t).exp() * (x0 * (wd * t).cos() + (v0 + z * w * x0) / wd * (wd * t).sin())
        } else {
            let s = (z * z - 1.0).sqrt();
            let (r1, r2) = (-w * (z - s), -w * (z + s));
            let b = (v0 - r1 * x0) / (r2 - r1);
            let a = x0 - b;
            a * (r1 * t).exp() + b * (r2 * t).exp()
        }
    }

    /// Its velocity `t` s after the start.
    pub fn velocity(self, x0: f64, v0: f64, t: f64) -> f64 {
        let h = 1e-5;
        let a = (t - h).max(0.0);
        (self.displacement(x0, v0, t + h) - self.displacement(x0, v0, a)) / (t + h - a)
    }

    /// When a spring over a unit distance, started with velocity `v0` (in distances per
    /// second, towards the target), stays at rest: within `epsilon` of its end and slower than
    /// `epsilon` × 2 per second.
    ///
    /// Computed in O(1) from the analytic envelope of each damping regime (underdamped,
    /// critical, overdamped), then refined on the 1/240 s grid near the envelope bound.
    pub fn settle_time(self, v0: f64, epsilon: f64) -> f64 {
        if !(epsilon > 0.0) || !epsilon.is_finite() {
            return 0.0;
        }
        let eps_x = epsilon.max(1e-12);
        let eps_v = (epsilon * 2.0).max(1e-12);
        let w = self.omega();
        if !(w > 0.0) || !w.is_finite() || !v0.is_finite() {
            return 0.0;
        }
        let z = self.damping_ratio();
        let vel0 = -v0;

        // Solve `(a + b * t) * exp(-w * t) <= eps` for `t >= 0` (critically damped envelope).
        let solve_crit = |a: f64, b: f64, eps: f64| -> f64 {
            if a <= eps && b == 0.0 {
                return 0.0;
            }
            if b <= 0.0 {
                return (a / eps).ln().max(0.0) / w;
            }
            let peak = ((b - w * a) / (w * b)).max(0.0);
            if (a + b * peak) * (-w * peak).exp() <= eps {
                return 0.0;
            }
            let ln_eps = eps.ln();
            let mut t = peak + 1.0 / w;
            for _ in 0..16 {
                let lin = a + b * t;
                let g = lin.ln() - w * t - ln_eps;
                let dg = b / lin - w;
                if dg >= 0.0 {
                    t += 1.0 / w;
                    continue;
                }
                let dt = g / dg;
                t = (t - dt).max(peak);
                if dt.abs() <= 1e-12 * t.max(1.0) {
                    break;
                }
            }
            t
        };

        let est = if (z - 1.0).abs() < 1e-6 {
            let c0 = 1.0f64;
            let c1 = vel0 + w * c0;
            solve_crit(c0.abs(), c1.abs(), eps_x).max(solve_crit(vel0.abs(), (w * c1).abs(), eps_v))
        } else if z < 1.0 {
            let wd = w * (1.0 - z * z).sqrt();
            let b = (vel0 + z * w) / wd;
            let amp = 1.0_f64.hypot(b);
            let ratio = (amp / eps_x).max((w * amp) / eps_v);
            ratio.ln().max(0.0) / (z * w)
        } else {
            let s = (z * z - 1.0).sqrt();
            let (r1, r2) = (-w * (z - s), -w * (z + s));
            let b = (vel0 - r1) / (r2 - r1);
            let a = 1.0 - b;
            let slow_x = if a.abs() > 0.0 {
                (a.abs() / eps_x).ln().max(0.0) / -r1
            } else {
                0.0
            };
            let slow_v = if (a * r1).abs() > 0.0 {
                ((a * r1).abs() / eps_v).ln().max(0.0) / -r1
            } else {
                0.0
            };
            let fast_x = if b.abs() > 0.0 {
                (b.abs() / eps_x).ln().max(0.0) / -r2
            } else {
                0.0
            };
            let fast_v = if (b * r2).abs() > 0.0 {
                ((b * r2).abs() / eps_v).ln().max(0.0) / -r2
            } else {
                0.0
            };
            // Account for the sum of both exponentials when both contribute near the estimate.
            let combined_x = ((a.abs() + b.abs()) / eps_x).ln().max(0.0) / -r1;
            let combined_v = (((a * r1).abs() + (b * r2).abs()) / eps_v).ln().max(0.0) / -r1;
            slow_x
                .max(slow_v)
                .max(fast_x)
                .max(fast_v)
                .min(combined_x.max(combined_v))
        };

        if !est.is_finite() || est < 0.0 {
            return 0.0;
        }
        let step = 1.0 / 240.0;
        let settled = |t: f64| {
            self.displacement(1.0, vel0, t).abs() < epsilon
                && self.velocity(1.0, vel0, t).abs() < epsilon * 2.0
        };
        let mut t = (est / step).ceil() * step;
        if !t.is_finite() {
            return est;
        }
        let mut fwd = 0usize;
        while !settled(t) {
            if fwd >= 240 {
                return est;
            }
            t += step;
            fwd += 1;
        }
        // Step back onto the earliest settled 1/240 s grid point within the envelope's settled tail.
        let mut back = 0usize;
        while back < 240 && t >= step && settled(t - step) {
            t -= step;
            back += 1;
        }
        t
    }

    /// The spring's progress from 0 to 1 `t` s after it started at rest (it may pass 1).
    pub fn progress(self, t: f64) -> f64 {
        1.0 - self.displacement(1.0, 0.0, t)
    }

    /// The spring as the easing of a keyframe segment: its progress normalized to reach 1 at
    /// the segment's end, `t` from 0 to 1.
    pub fn ease(self, t: f64) -> f64 {
        if t <= 0.0 {
            return 0.0;
        }
        let end = self.progress(self.duration);
        let at = self.progress(t * self.duration);
        if end.abs() < 1e-9 { at } else { at / end }
    }
}

/// A cubic Bézier easing with control points `(x1, y1)`, `(x2, y2)` at progress `t`.
pub fn cubic_bezier(x1: f64, y1: f64, x2: f64, y2: f64, t: f64) -> f64 {
    if t <= 0.0 {
        return 0.0;
    }
    if t >= 1.0 {
        return 1.0;
    }
    if x1 == y1 && x2 == y2 {
        return t;
    }
    // Polynomial coefficients for B(u) = ((a*u + b)*u + c)*u.
    let cx = 3.0 * x1;
    let bx = 3.0 * (x2 - x1) - cx;
    let ax = 1.0 - cx - bx;

    let cy = 3.0 * y1;
    let by = 3.0 * (y2 - y1) - cy;
    let ay = 1.0 - cy - by;

    let sample_x = |u: f64| ((ax * u + bx) * u + cx) * u;
    let deriv_x = |u: f64| (3.0 * ax * u + 2.0 * bx) * u + cx;
    let sample_y = |u: f64| ((ay * u + by) * u + cy) * u;

    // Solve x(u) = t by Newton-Raphson with a bracketed bisection fallback (x is monotone for
    // x1, x2 in 0 … 1).
    let (mut lo, mut hi) = (0.0, 1.0);
    let mut u = t;
    for _ in 0..8 {
        let err = sample_x(u) - t;
        if err == 0.0 {
            return sample_y(u);
        }
        if err < 0.0 {
            lo = u;
        } else {
            hi = u;
        }
        let dx = deriv_x(u);
        if dx.abs() < 1e-12 {
            break;
        }
        let du = err / dx;
        if du.abs() < 1e-12 && err.abs() < 1e-12 {
            return sample_y((u - du).clamp(lo, hi));
        }
        let next = u - du;
        if next <= lo || next >= hi {
            break;
        }
        u = next;
    }
    for _ in 0..40 {
        let mid = 0.5 * (lo + hi);
        if (hi - lo) <= 1e-12 {
            u = mid;
            break;
        }
        let err = sample_x(mid) - t;
        if err == 0.0 {
            return sample_y(mid);
        }
        if err < 0.0 {
            lo = mid;
        } else {
            hi = mid;
        }
        u = mid;
    }
    sample_y(u)
}

/// `steps(n, position)` at progress `t` (CSS Easing 1 §3).
pub fn steps(n: u16, position: StepPosition, t: f64) -> f64 {
    let n = f64::from(n.max(1));
    let t = t.clamp(0.0, 1.0);
    let (jumps, offset) = match position {
        StepPosition::JumpStart => (n, 1.0),
        StepPosition::JumpNone => (n - 1.0, 0.0),
        StepPosition::JumpBoth => (n + 1.0, 1.0),
        _ => (n, 0.0),
    };
    let step = (t * n).floor() + offset;
    let step = if t >= 1.0 { jumps } else { step };
    (step / jumps.max(1.0)).clamp(0.0, 1.0)
}

/// `linear(…)` at progress `t`: the line between the points around it (CSS Easing 2).
pub fn linear_points(points: &[LinearPoint], t: f64) -> f64 {
    let Some(first) = points.first() else {
        return t;
    };
    let t = t as f32;
    if t.is_nan() {
        return f64::from(points[points.len() - 1].output);
    }
    if t <= first.input {
        return f64::from(first.output);
    }
    let idx = points.partition_point(|p| p.input < t);
    if idx >= points.len() {
        return f64::from(points[points.len() - 1].output);
    }
    let (a, b) = (points[idx - 1], points[idx]);
    if b.input == a.input {
        return f64::from(b.output);
    }
    let u = (t - a.input) / (b.input - a.input);
    f64::from(a.output + (b.output - a.output) * u)
}

/// The control points of a cubic easing; `None` for `steps()`, `linear()` and a spring.
pub fn control_points(e: &Easing) -> Option<[f32; 4]> {
    Some(match e {
        Easing::Linear => [0.0, 0.0, 1.0, 1.0],
        Easing::Ease => [0.25, 0.1, 0.25, 1.0],
        Easing::EaseIn => [0.42, 0.0, 1.0, 1.0],
        Easing::EaseOut => [0.0, 0.0, 0.58, 1.0],
        Easing::EaseInOut => [0.42, 0.0, 0.58, 1.0],
        Easing::CubicBezier(a, b, c, d) => [*a, *b, *c, *d],
        Easing::Steps(..) | Easing::Spring(_) | Easing::Points(_) => return None,
    })
}

/// An easing's output at progress `t` (0 … 1) of its time. A spring here is the keyframe
/// segment's form: its curve normalized to reach 1 at the end.
pub fn ease(e: &Easing, t: f64) -> f64 {
    match e {
        Easing::Linear => t.clamp(0.0, 1.0),
        Easing::Steps(n, p) => steps(*n, *p, t),
        Easing::Spring(b) => Spring::new(1.0, f64::from(*b)).ease(t),
        Easing::Points(p) => linear_points(p, t),
        cubic => {
            let [x1, y1, x2, y2] = control_points(cubic).unwrap_or([0.25, 0.1, 0.25, 1.0]);
            cubic_bezier(
                f64::from(x1),
                f64::from(y1),
                f64::from(x2),
                f64::from(y2),
                t,
            )
        }
    }
}

/// How many `linear()` points a sampled spring segment gets.
pub const SPRING_SAMPLES: usize = 48;

/// A spring segment as `linear()` points: what a host plays as linear key frames, with no
/// spring math of its own.
pub fn spring_points(bounce: f32) -> Vec<LinearPoint> {
    let s = Spring::new(1.0, f64::from(bounce));
    let end = s.progress(1.0);
    let norm = end.abs() >= 1e-9;
    (0..=SPRING_SAMPLES)
        .map(|i| {
            let t = i as f64 / SPRING_SAMPLES as f64;
            let output = if i == 0 {
                0.0
            } else {
                let at = s.progress(t);
                if norm { at / end } else { at }
            };
            LinearPoint {
                input: t as f32,
                output: output as f32,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64, eps: f64) -> bool {
        (a - b).abs() <= eps
    }

    #[test]
    fn cubic_ends_and_linear() {
        for e in [
            Easing::Ease,
            Easing::EaseIn,
            Easing::EaseOut,
            Easing::EaseInOut,
        ] {
            assert!(close(ease(&e, 0.0), 0.0, 1e-9));
            assert!(close(ease(&e, 1.0), 1.0, 1e-9));
        }
        // cubic-bezier(0, 0, 1, 1) is the identity.
        for t in [0.1, 0.37, 0.5, 0.9] {
            assert!(close(cubic_bezier(0.0, 0.0, 1.0, 1.0, t), t, 1e-6));
        }
    }

    #[test]
    fn ease_matches_the_browsers() {
        // `ease` at half time: 0.8024 (Chrome's and WebKit's value, to four places).
        assert!(close(ease(&Easing::Ease, 0.5), 0.8024, 5e-4));
        // `ease-in-out` is symmetric about its middle.
        assert!(close(ease(&Easing::EaseInOut, 0.5), 0.5, 1e-6));
        let (a, b) = (
            ease(&Easing::EaseInOut, 0.25),
            ease(&Easing::EaseInOut, 0.75),
        );
        assert!(close(a + b, 1.0, 1e-6));
        // `ease-in` starts slow, `ease-out` fast.
        assert!(ease(&Easing::EaseIn, 0.25) < 0.25);
        assert!(ease(&Easing::EaseOut, 0.25) > 0.25);
    }

    #[test]
    fn steps_positions() {
        use StepPosition::*;
        // CSS Easing 1 §3.1's figures: steps(4, …) at 0, just inside the first step, the end.
        assert_eq!(steps(4, JumpEnd, 0.0), 0.0);
        assert_eq!(steps(4, JumpEnd, 0.26), 0.25);
        assert_eq!(steps(4, JumpEnd, 1.0), 1.0);
        assert_eq!(steps(4, JumpStart, 0.0), 0.25);
        assert_eq!(steps(4, JumpStart, 0.26), 0.5);
        assert_eq!(steps(4, JumpNone, 0.0), 0.0);
        assert!(close(steps(4, JumpNone, 0.26), 1.0 / 3.0, 1e-9));
        assert_eq!(steps(4, JumpNone, 0.99), 1.0);
        assert!(close(steps(4, JumpBoth, 0.0), 0.2, 1e-9));
        assert!(close(steps(4, JumpBoth, 0.99), 0.8, 1e-9));
        assert_eq!(steps(4, JumpBoth, 1.0), 1.0);
    }

    #[test]
    fn linear_points_interpolate() {
        // linear(0, 0.25 75%, 1)
        let p = [
            LinearPoint {
                input: 0.0,
                output: 0.0,
            },
            LinearPoint {
                input: 0.75,
                output: 0.25,
            },
            LinearPoint {
                input: 1.0,
                output: 1.0,
            },
        ];
        assert!(close(linear_points(&p, 0.375), 0.125, 1e-6));
        assert!(close(linear_points(&p, 0.75), 0.25, 1e-6));
        assert!(close(linear_points(&p, 0.875), 0.625, 1e-6));
        assert!(close(linear_points(&p, 1.0), 1.0, 1e-6));
    }

    #[test]
    fn spring_physics() {
        // Critically damped (bounce 0): never passes its target.
        let s = Spring::new(0.5, 0.0);
        assert!(close(s.damping_ratio(), 1.0, 1e-12));
        let mut t = 0.0;
        while t < 3.0 {
            assert!(s.progress(t) <= 1.0 + 1e-9);
            t += 0.01;
        }
        // A bouncy one overshoots, then settles.
        let b = Spring::new(0.5, 0.5);
        let peak = (0..300)
            .map(|i| b.progress(f64::from(i) * 0.01))
            .fold(0.0, f64::max);
        assert!(peak > 1.05);
        let settle = b.settle_time(0.0, 1e-3);
        assert!(settle > 0.5 && settle < 5.0);
        assert!(close(b.progress(settle), 1.0, 1e-3));
        // Core Animation's numbers for mass 1.
        let w = 2.0 * PI / 0.5;
        assert!(close(b.stiffness(), w * w, 1e-9));
        assert!(close(b.damping(), 2.0 * 0.5 * w, 1e-9));
        // A start velocity towards the target settles no sooner than it would at rest when it
        // overshoots more; the settle time stays finite.
        assert!(b.settle_time(8.0, 1e-3) < 60.0);
    }

    #[test]
    fn spring_segment_reaches_its_end() {
        for bounce in [-0.5f32, 0.0, 0.3, 0.8] {
            let p = spring_points(bounce);
            assert_eq!(p.len(), SPRING_SAMPLES + 1);
            assert_eq!(p[0].output, 0.0);
            assert!((p[SPRING_SAMPLES].output - 1.0).abs() < 1e-5);
            assert!(p.windows(2).all(|w| w[0].input < w[1].input));
        }
    }

    fn cubic_bezier_bisect(x1: f64, y1: f64, x2: f64, y2: f64, t: f64) -> f64 {
        let t = t.clamp(0.0, 1.0);
        let bez = |a: f64, b: f64, u: f64| {
            3.0 * a * u * (1.0 - u).powi(2) + 3.0 * b * u * u * (1.0 - u) + u.powi(3)
        };
        let (mut lo, mut hi) = (0.0, 1.0);
        for _ in 0..40 {
            let mid = (lo + hi) / 2.0;
            if bez(x1, x2, mid) < t {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        bez(y1, y2, (lo + hi) / 2.0)
    }

    fn linear_points_scan(points: &[LinearPoint], t: f64) -> f64 {
        let Some(first) = points.first() else {
            return t;
        };
        let t = t as f32;
        if t <= first.input {
            return f64::from(first.output);
        }
        for w in points.windows(2) {
            let (a, b) = (w[0], w[1]);
            if t <= b.input {
                if b.input == a.input {
                    return f64::from(b.output);
                }
                let u = (t - a.input) / (b.input - a.input);
                return f64::from(a.output + (b.output - a.output) * u);
            }
        }
        f64::from(points[points.len() - 1].output)
    }

    #[test]
    fn cubic_bezier_newton_matches_bisection_grid() {
        let curves = [
            [0.0, 0.0, 1.0, 1.0],
            [0.25, 0.1, 0.25, 1.0],
            [0.42, 0.0, 1.0, 1.0],
            [0.0, 0.0, 0.58, 1.0],
            [0.42, 0.0, 0.58, 1.0],
            [0.0, 1.0, 1.0, 0.0],
            [0.3, -0.5, 0.7, 1.6],
            [0.99, 0.0, 0.01, 1.0],
            [0.0, 0.0, 0.0, 1.0],
            [1.0, 0.0, 1.0, 1.0],
        ];
        for [x1, y1, x2, y2] in curves {
            assert_eq!(cubic_bezier(x1, y1, x2, y2, 0.0), 0.0);
            assert_eq!(cubic_bezier(x1, y1, x2, y2, 1.0), 1.0);
            for i in 1..200 {
                let t = f64::from(i) / 200.0;
                let got = cubic_bezier(x1, y1, x2, y2, t);
                let want = cubic_bezier_bisect(x1, y1, x2, y2, t);
                assert!(
                    (got - want).abs() < 1e-9,
                    "curve ({x1},{y1},{x2},{y2}) at t={t}: got={got}, want={want}, diff={}",
                    (got - want).abs()
                );
            }
        }
        // `(1, 0, 0, 1)` has a triple root (`x'(0.5) = 0`) where 40-step `<` bisection drifts
        // left by ~3e-6; verify exact midpoint, monotonicity, and agreement away from `t = 0.5`.
        assert_eq!(cubic_bezier(1.0, 0.0, 0.0, 1.0, 0.5), 0.5);
        let mut prev = 0.0;
        for i in 0..=200 {
            let t = f64::from(i) / 200.0;
            let got = cubic_bezier(1.0, 0.0, 0.0, 1.0, t);
            assert!(got >= prev - 1e-12, "non-monotone at t={t}: {got} < {prev}");
            prev = got;
            if (t - 0.5).abs() > 0.02 {
                let want = cubic_bezier_bisect(1.0, 0.0, 0.0, 1.0, t);
                assert!(
                    (got - want).abs() < 1e-9,
                    "(1,0,0,1) at t={t}: got={got}, want={want}"
                );
            }
        }
    }

    #[test]
    fn linear_points_binary_search_matches_scan() {
        let lp = |list: &[(f32, f32)]| -> Vec<LinearPoint> {
            list.iter()
                .map(|&(input, output)| LinearPoint { input, output })
                .collect()
        };
        let sets = [
            Vec::new(),
            lp(&[(0.5, 0.4)]),
            lp(&[(0.0, 0.0), (1.0, 1.0)]),
            lp(&[(0.0, 0.0), (0.25, 0.75), (1.0, 1.0)]),
            lp(&[(0.0, 0.0), (0.5, 0.2), (0.5, 0.8), (0.8, 1.2), (1.0, 1.0)]),
            lp(&[(0.2, 0.1), (0.7, 0.9)]),
            spring_points(0.3),
        ];
        let ts: Vec<f64> = (0..=40)
            .map(|i| f64::from(i) / 40.0)
            .chain([-0.25, 0.125 + 1e-9, 0.2499999, 0.5 - 1e-6, 0.5, 0.5 + 1e-6, 1.25])
            .collect();
        for pts in &sets {
            for &t in &ts {
                assert_eq!(linear_points(pts, t), linear_points_scan(pts, t), "t={t}");
            }
        }
    }

    #[test]
    fn spring_points_matches_ease_formula() {
        for bounce in [-0.8f32, -0.4, 0.0, 0.3, 0.7, 0.95] {
            let s = Spring::new(1.0, f64::from(bounce));
            let pts = spring_points(bounce);
            for (i, p) in pts.iter().enumerate() {
                let t = i as f64 / SPRING_SAMPLES as f64;
                let want = s.ease(t) as f32;
                assert!(
                    (f64::from(p.output) - f64::from(want)).abs() < 1e-12,
                    "bounce={bounce} i={i}: got={}, want={want}",
                    p.output
                );
            }
        }
    }

    #[test]
    fn settle_time_exceeds_60s_and_holds_across_regimes() {
        let eps = 1e-3;
        // Slow critically damped spring settles well past 60 s.
        let slow = Spring::new(100.0, 0.0);
        let t = slow.settle_time(0.0, eps);
        assert!(t > 60.0, "expected real settle time > 60 s, got {t}");
        assert!(slow.displacement(1.0, 0.0, t).abs() < eps);
        assert!(slow.velocity(1.0, 0.0, t).abs() < eps * 2.0);
        assert!(
            slow.displacement(1.0, 0.0, t - 1.0 / 240.0).abs() >= eps
                || slow.velocity(1.0, 0.0, t - 1.0 / 240.0).abs() >= eps * 2.0
        );

        // Grid across all three damping regimes (overdamped, critical, underdamped) and
        // positive/zero/negative start velocities.
        for duration in [0.1, 0.3, 0.5, 1.0, 5.0, 100.0] {
            for bounce in [-0.8, -0.4, 0.0, 0.3, 0.6, 0.9] {
                let s = Spring::new(duration, bounce);
                for v0 in [-5.0, 0.0, 2.5, 10.0] {
                    let t = s.settle_time(v0, eps);
                    assert!(t.is_finite() && t > 0.0, "d={duration} b={bounce} v0={v0}: t={t}");
                    let disp = s.displacement(1.0, -v0, t).abs();
                    let vel = s.velocity(1.0, -v0, t).abs();
                    assert!(
                        disp < eps && vel < eps * 2.0,
                        "d={duration} b={bounce} v0={v0} at t={t}: disp={disp}, vel={vel}"
                    );
                }
            }
        }
    }

    #[test]
    fn settle_time_handles_non_finite_and_non_positive_inputs() {
        assert_eq!(Spring::new(f64::INFINITY, 0.0).settle_time(0.0, 1e-3), 0.0);
        assert_eq!(Spring::new(1.0, 0.0).settle_time(0.0, 0.0), 0.0);
        assert_eq!(Spring::new(1.0, 0.0).settle_time(0.0, -1.0), 0.0);
        assert_eq!(Spring::new(1.0, 0.0).settle_time(f64::NAN, 1e-3), 0.0);
        let huge = Spring::new(1e12, 0.0).settle_time(0.0, 1e-3);
        assert!(huge.is_finite() && huge > 0.0);
    }

    #[test]
    fn linear_points_handles_nan_without_panicking() {
        let pts = [
            LinearPoint { input: 0.0, output: 0.0 },
            LinearPoint { input: 1.0, output: 1.0 },
        ];
        assert_eq!(linear_points(&pts, f64::NAN), 1.0);
    }
}
