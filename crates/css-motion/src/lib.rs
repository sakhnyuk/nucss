//! CSS transitions and animations, decided in Rust and played by a host.
//!
//! The engine (`nucss-engine`) knows a node's old and new computed values at every
//! restyle. This crate holds what turns that into motion, with nothing of a platform in it, so
//! every host plays the same decisions:
//!
//! - [`decl`]: a node's `transition-*` and `animation-*` declarations, paired as CSS pairs
//!   them;
//! - [`easing`]: easing functions and the spring, in closed form;
//! - [`interp`]: which styles a host's compositor animates and which values interpolate;
//! - [`transitions`]: when a transition starts, retargets, reverses or is cancelled (CSS
//!   Transitions 1 §3);
//! - [`animations`]: which keyframe animations run as the node's list changes, and their
//!   tracks;
//! - [`sample`]: where a keyframe animation is at a moment, for what the engine steps itself;
//! - [`compose`]: `animation-composition`, a key frame's value over the value under it;
//! - [`wire`]: the motion records a host's animator receives — which style animates, how long,
//!   along which curve — immediately before the paint batch they belong to.
//!
//! A host animates from the value on screen to the value the paint sets (an interrupted
//! transition continues from where it is, whatever the platform's interpolation showed); the
//! engine keeps the time, which is all CSS's rules for retargeting and reversing need.
//!
//! See docs/internals/MOTION.md for the C ABI and what runs.

#![forbid(unsafe_code)]

pub mod animations;
pub mod compose;
pub mod decl;
pub mod easing;
pub mod interp;
pub mod sample;
pub mod transitions;
pub mod wire;

pub use decl::{AnimationItem, Declared, TransitionItem};
pub use transitions::{Decision, Running, Transitions};
pub use wire::{Animation, Curve, Frame, Record, Track, Transition};

use css_schema::Easing;

/// The curve a host plays for a transition of `duration` ms with this easing. A spring gets
/// Core Animation's numbers and its settle time, from rest or with `velocity`: its start
/// velocity as a share of the distance per second (0 at rest).
pub fn transition_curve(easing: &Easing, duration: f32, velocity: f64) -> Curve {
    match easing {
        Easing::Steps(n, position) => Curve::Steps(*n, *position),
        Easing::Points(points) => Curve::Points(points.to_vec()),
        Easing::Spring(bounce) => {
            let s = easing::Spring::new(f64::from(duration.max(0.0)) / 1000.0, f64::from(*bounce));
            let settle = if duration > 0.0 {
                s.settle_time(velocity, 1e-3)
            } else {
                0.0
            };
            Curve::Spring {
                stiffness: s.stiffness() as f32,
                damping: s.damping() as f32,
                settle: (settle * 1000.0) as f32,
            }
        }
        cubic => Curve::Cubic(easing::control_points(cubic).unwrap_or([0.25, 0.1, 0.25, 1.0])),
    }
}

/// The curve of a keyframe segment: a spring is sampled into `linear()` points, so a host
/// needs no spring math for key frames.
pub fn segment_curve(easing: &Easing) -> Curve {
    match easing {
        Easing::Spring(bounce) => Curve::Points(easing::spring_points(*bounce)),
        other => transition_curve(other, 0.0, 0.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curves_for_a_host() {
        assert_eq!(
            transition_curve(&Easing::Linear, 200.0, 0.0),
            Curve::Cubic([0.0, 0.0, 1.0, 1.0])
        );
        assert_eq!(transition_curve(&Easing::Ease, 200.0, 0.0), Curve::EASE);
        let Curve::Spring {
            stiffness,
            damping,
            settle,
        } = transition_curve(&Easing::Spring(0.0), 500.0, 0.0)
        else {
            panic!("a spring")
        };
        // ω₀ = 2π / 0.5 s; critically damped: damping 2ω₀.
        let w = 2.0 * std::f32::consts::PI / 0.5;
        assert!((stiffness - w * w).abs() < 1e-2);
        assert!((damping - 2.0 * w).abs() < 1e-3);
        assert!(settle > 500.0 && settle < 2000.0);
        // In a keyframe segment a spring is points.
        assert!(matches!(segment_curve(&Easing::Spring(0.3)), Curve::Points(p) if p.len() > 10));
    }
}
