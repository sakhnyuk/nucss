//! What a node declares about motion: its `transition-*` and `animation-*` longhands, paired
//! as CSS pairs them. Computed once per cascade result and shared with it.

use css_schema::motion::{
    AnimationDirection, AnimationTimeline, Composition, FillMode, PlayState,
};
use css_schema::{Easing, Style, StyleProp, TransitionTarget};

/// One item of a node's transition list (CSS Transitions 1 §2).
#[derive(Clone, Debug, PartialEq)]
pub struct TransitionItem {
    pub target: TransitionTarget,
    /// In ms, never negative.
    pub duration: f32,
    /// In ms; may be negative.
    pub delay: f32,
    pub easing: Easing,
    /// `transition-behavior: allow-discrete`.
    pub discrete: bool,
}

impl TransitionItem {
    /// The combined duration (CSS Transitions 1 §3): a transition starts only when it is
    /// greater than 0.
    pub fn combined(&self) -> f32 {
        self.duration.max(0.0) + self.delay
    }
}

/// One item of a node's animation list (CSS Animations 1 §3).
#[derive(Clone, Debug, PartialEq)]
pub struct AnimationItem {
    pub name: String,
    /// One iteration, in ms.
    pub duration: f32,
    /// In ms; may be negative.
    pub delay: f32,
    /// A number ≥ 0, or −1 for `infinite`.
    pub iterations: f32,
    pub direction: AnimationDirection,
    pub fill: FillMode,
    pub paused: bool,
    pub easing: Easing,
    pub composition: Composition,
}

/// A node's motion declarations.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Declared {
    /// In `transition-property` order.
    pub transitions: Vec<TransitionItem>,
    /// In `animation-name` order, `none` and animations on another timeline than the clock
    /// left out.
    pub animations: Vec<AnimationItem>,
}

/// The `i`th value of a list that CSS repeats until it is long enough (CSS Transitions 1 §2,
/// CSS Animations 1 §3); `default` for an empty list.
fn at<T: Clone>(list: Option<&Vec<T>>, i: usize, default: T) -> T {
    match list {
        Some(l) if !l.is_empty() => l[i % l.len()].clone(),
        _ => default,
    }
}

impl Declared {
    /// The motion a node's declarations ask for: `decls` are its final declarations in cascade
    /// order (a later one of a property wins), `var()` substituted. `None` when nothing of it
    /// can ever run — no transition with a combined duration above 0 and no animation — so
    /// the node costs nothing more.
    pub fn of(decls: &[Style]) -> Option<Declared> {
        let (mut t_props, mut t_durations, mut t_easings, mut t_delays, mut t_behaviors) =
            (None, None, None, None, None);
        let (mut names, mut durations, mut easings, mut delays) = (None, None, None, None);
        let (mut counts, mut directions, mut fills, mut states) = (None, None, None, None);
        let (mut timelines, mut compositions) = (None, None);
        let mut any = false;
        for d in decls {
            match d {
                Style::TransitionProperty(v) => t_props = Some(v),
                Style::TransitionDuration(v) => t_durations = Some(v),
                Style::TransitionTimingFunction(v) => t_easings = Some(v),
                Style::TransitionDelay(v) => t_delays = Some(v),
                Style::TransitionBehavior(v) => t_behaviors = Some(v),
                Style::AnimationName(v) => names = Some(v),
                Style::AnimationDuration(v) => durations = Some(v),
                Style::AnimationTimingFunction(v) => easings = Some(v),
                Style::AnimationDelay(v) => delays = Some(v),
                Style::AnimationIterationCount(v) => counts = Some(v),
                Style::AnimationDirection(v) => directions = Some(v),
                Style::AnimationFillMode(v) => fills = Some(v),
                Style::AnimationPlayState(v) => states = Some(v),
                Style::AnimationTimeline(v) => timelines = Some(v),
                Style::AnimationComposition(v) => compositions = Some(v),
                _ => continue,
            }
            any = true;
        }
        if !any {
            return None;
        }
        let mut out = Declared::default();
        // `transition-property` sets the number of items; its initial value is `all`.
        let all = vec![TransitionTarget::All];
        let targets = t_props.unwrap_or(&all);
        for (i, target) in targets.iter().enumerate() {
            out.transitions.push(TransitionItem {
                target: *target,
                duration: at(t_durations, i, 0.0).max(0.0),
                delay: at(t_delays, i, 0.0),
                easing: at(t_easings, i, Easing::Ease),
                discrete: at(t_behaviors, i, false),
            });
        }
        if !out.transitions.iter().any(|t| t.combined() > 0.0) {
            out.transitions.clear();
        }
        // `animation-name` sets the number of items.
        for (i, name) in names.into_iter().flatten().enumerate() {
            let Some(name) = name else { continue };
            // Scroll- and view-driven timelines don't run here (the compiler says so); `none`
            // is CSS's inactive animation.
            if at(timelines, i, AnimationTimeline::Auto) != AnimationTimeline::Auto {
                continue;
            }
            out.animations.push(AnimationItem {
                name: name.clone(),
                duration: at(durations, i, 0.0).max(0.0),
                delay: at(delays, i, 0.0),
                iterations: at(counts, i, 1.0),
                direction: at(directions, i, AnimationDirection::Normal),
                fill: at(fills, i, FillMode::None),
                paused: at(states, i, PlayState::Running) == PlayState::Paused,
                easing: at(easings, i, Easing::Ease),
                composition: at(compositions, i, Composition::Replace),
            });
        }
        (!out.transitions.is_empty() || !out.animations.is_empty()).then_some(out)
    }

    /// Whether some `transition-property` of the node matches a layout property (`all` does):
    /// without one, and with none running, a change of its layout style starts nothing.
    pub fn transitions_layout(&self) -> bool {
        self.transitions.iter().any(|t| match t.target {
            TransitionTarget::All => true,
            TransitionTarget::Prop(p) => crate::interp::is_layout(p),
        })
    }

    /// The transition item that applies to `prop`: the last one that names it or `all` (CSS
    /// Transitions 1 §2: "the last item … is the one used"), if any.
    pub fn transition_for(&self, prop: StyleProp) -> Option<&TransitionItem> {
        self.transitions.iter().rev().find(|t| match t.target {
            TransitionTarget::All => true,
            TransitionTarget::Prop(p) => p == prop,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn props(list: &[StyleProp]) -> Style {
        Style::TransitionProperty(list.iter().map(|p| TransitionTarget::Prop(*p)).collect())
    }

    #[test]
    fn a_layout_property_among_the_transitions() {
        let of = |list: Style| {
            Declared::of(&[list, Style::TransitionDuration(vec![200.0])])
                .unwrap()
                .transitions_layout()
        };
        assert!(!of(props(&[
            StyleProp::Opacity,
            StyleProp::BackgroundColor
        ])));
        assert!(of(props(&[StyleProp::Opacity, StyleProp::PaddingLeft])));
        assert!(of(Style::TransitionProperty(vec![TransitionTarget::All])));
    }

    #[test]
    fn nothing_declared_is_nothing() {
        assert_eq!(Declared::of(&[]), None);
        assert_eq!(Declared::of(&[Style::Opacity(0.5)]), None);
        // The initial values: `all 0s` never runs.
        assert_eq!(Declared::of(&[props(&[StyleProp::Opacity])]), None);
        assert_eq!(
            Declared::of(&[
                Style::TransitionProperty(vec![TransitionTarget::All]),
                Style::TransitionDuration(vec![0.0]),
            ]),
            None
        );
        // `animation-name: none`.
        assert_eq!(
            Declared::of(&[
                Style::AnimationName(vec![None]),
                Style::AnimationDuration(vec![300.0])
            ]),
            None
        );
    }

    #[test]
    fn lists_repeat_until_long_enough() {
        let d = Declared::of(&[
            props(&[
                StyleProp::Opacity,
                StyleProp::Transform,
                StyleProp::BackgroundColor,
            ]),
            Style::TransitionDuration(vec![100.0, 200.0]),
            Style::TransitionDelay(vec![50.0]),
            Style::TransitionTimingFunction(vec![Easing::Linear, Easing::EaseIn]),
            Style::TransitionBehavior(vec![false, true]),
        ])
        .unwrap();
        let got: Vec<_> = d
            .transitions
            .iter()
            .map(|t| (t.duration, t.delay, t.easing.clone(), t.discrete))
            .collect();
        assert_eq!(
            got,
            [
                (100.0, 50.0, Easing::Linear, false),
                (200.0, 50.0, Easing::EaseIn, true),
                (100.0, 50.0, Easing::Linear, false),
            ]
        );
    }

    #[test]
    fn duration_without_a_property_is_all() {
        let d = Declared::of(&[Style::TransitionDuration(vec![300.0])]).unwrap();
        assert_eq!(d.transitions.len(), 1);
        assert_eq!(d.transitions[0].target, TransitionTarget::All);
        assert!(d.transition_for(StyleProp::Opacity).is_some());
    }

    #[test]
    fn the_last_matching_item_wins() {
        // `transition: all 1s, opacity 0s`: opacity doesn't transition, the rest does.
        let d = Declared::of(&[
            Style::TransitionProperty(vec![
                TransitionTarget::All,
                TransitionTarget::Prop(StyleProp::Opacity),
            ]),
            Style::TransitionDuration(vec![1000.0, 0.0]),
        ])
        .unwrap();
        assert_eq!(d.transition_for(StyleProp::Opacity).unwrap().duration, 0.0);
        assert_eq!(
            d.transition_for(StyleProp::Transform).unwrap().duration,
            1000.0
        );
        // A property named twice: the later item.
        let d = Declared::of(&[
            props(&[StyleProp::Opacity, StyleProp::Opacity]),
            Style::TransitionDuration(vec![100.0, 700.0]),
        ])
        .unwrap();
        assert_eq!(
            d.transition_for(StyleProp::Opacity).unwrap().duration,
            700.0
        );
        assert!(d.transition_for(StyleProp::Transform).is_none());
    }

    #[test]
    fn a_later_declaration_of_a_longhand_wins() {
        let d = Declared::of(&[
            props(&[StyleProp::Opacity]),
            Style::TransitionDuration(vec![100.0]),
            Style::TransitionDuration(vec![900.0]),
        ])
        .unwrap();
        assert_eq!(d.transitions[0].duration, 900.0);
    }

    #[test]
    fn a_delay_alone_starts_a_transition() {
        // Combined duration: max(duration, 0) + delay.
        let d = Declared::of(&[
            props(&[StyleProp::Opacity]),
            Style::TransitionDelay(vec![200.0]),
        ])
        .unwrap();
        assert_eq!(d.transitions[0].combined(), 200.0);
        // A negative delay as long as the duration leaves nothing.
        assert_eq!(
            Declared::of(&[
                props(&[StyleProp::Opacity]),
                Style::TransitionDuration(vec![200.0]),
                Style::TransitionDelay(vec![-200.0]),
            ]),
            None
        );
    }

    #[test]
    fn animations_pair_by_name() {
        let d = Declared::of(&[
            Style::AnimationName(vec![Some("a".into()), None, Some("b".into())]),
            Style::AnimationDuration(vec![100.0, 200.0]),
            Style::AnimationIterationCount(vec![-1.0]),
            Style::AnimationPlayState(vec![PlayState::Running, PlayState::Paused]),
            Style::AnimationComposition(vec![Composition::Add]),
        ])
        .unwrap();
        // `none` keeps its place in the pairing and is left out.
        assert_eq!(d.animations.len(), 2);
        assert_eq!(
            (
                d.animations[0].name.as_str(),
                d.animations[0].duration,
                d.animations[0].paused
            ),
            ("a", 100.0, false)
        );
        assert_eq!(
            (
                d.animations[1].name.as_str(),
                d.animations[1].duration,
                d.animations[1].paused
            ),
            ("b", 100.0, false)
        );
        assert_eq!(d.animations[1].iterations, -1.0);
        assert_eq!(d.animations[1].composition, Composition::Add);
        assert_eq!(d.animations[0].easing, Easing::Ease);
        assert_eq!(d.animations[0].fill, FillMode::None);
    }

    #[test]
    fn an_animation_on_another_timeline_is_left_out() {
        use css_schema::motion::{Scroller, TimelineAxis};
        let d = Declared::of(&[
            Style::AnimationName(vec![Some("a".into()), Some("b".into())]),
            Style::AnimationDuration(vec![100.0]),
            Style::AnimationTimeline(vec![
                AnimationTimeline::ScrollProgress(Scroller::Nearest, TimelineAxis::Block),
                AnimationTimeline::Auto,
            ]),
        ])
        .unwrap();
        assert_eq!(d.animations.len(), 1);
        assert_eq!(d.animations[0].name, "b");
    }
}
