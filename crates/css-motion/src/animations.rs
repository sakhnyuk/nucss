//! Keyframe animations of one node (CSS Animations 1 and 2): which animations run as its
//! `animation-name` list changes, how far each is, and the tracks a host plays — per animated
//! style, its key frames by offset.
//!
//! The engine resolves an `@keyframes` rule for the node (its `var()`s, its font size, its
//! box) into [`ResolvedFrame`]s; [`tracks`] turns them into what goes on the wire.

use css_schema::{Easing, StyleProp};

use css_paint::StyleValue;

use crate::decl::AnimationItem;
use crate::wire::{Frame, Track};

/// A key frame of an `@keyframes` rule as computed for one node.
#[derive(Clone, Debug, PartialEq)]
pub struct ResolvedFrame {
    /// 0 … 1.
    pub offset: f32,
    /// Its `animation-timing-function`, for the segment that starts at it.
    pub easing: Option<Easing>,
    /// The computed values of the styles it declares.
    pub values: Vec<(StyleProp, StyleValue)>,
}

/// The tracks of an animation: for each style a frame declares, its key frames by ascending
/// offset. Frames of one offset merge, a later one over an earlier one (CSS Animations 1 §3:
/// the keyframes cascade). A style without a frame at 0 or at 1 gets one there with no value:
/// the element's own value (CSS's implicit key frames). `default` is the animation's timing
/// function, for a frame that names none. Styles in code order.
pub fn tracks(frames: &[ResolvedFrame], default: &Easing) -> Vec<Track> {
    let mut sorted: Vec<&ResolvedFrame> = frames.iter().collect();
    // Stable: frames of one offset keep their source order.
    sorted.sort_by(|a, b| a.offset.total_cmp(&b.offset));
    let mut props: Vec<StyleProp> = Vec::new();
    for f in &sorted {
        for (p, _) in &f.values {
            if !props.contains(p) {
                props.push(*p);
            }
        }
    }
    props.sort_by_key(|p| p.code());
    props
        .into_iter()
        .map(|prop| {
            let mut out: Vec<Frame> = Vec::new();
            for f in &sorted {
                let Some((_, value)) = f.values.iter().rev().find(|(p, _)| *p == prop) else {
                    continue;
                };
                let curve = crate::segment_curve(f.easing.as_ref().unwrap_or(default));
                match out.last_mut() {
                    Some(last) if last.offset == f.offset => {
                        last.value = Some(value.clone());
                        if f.easing.is_some() {
                            last.curve = curve;
                        }
                    }
                    _ => out.push(Frame {
                        offset: f.offset,
                        curve,
                        value: Some(value.clone()),
                    }),
                }
            }
            let implicit = |offset: f32| Frame {
                offset,
                curve: crate::segment_curve(default),
                value: None,
            };
            if out.first().is_none_or(|f| f.offset > 0.0) {
                out.insert(0, implicit(0.0));
            }
            if out.last().is_none_or(|f| f.offset < 1.0) {
                out.push(implicit(1.0));
            }
            Track {
                style: prop,
                frames: out,
            }
        })
        .collect()
}

/// An animation of a node that is running (or paused, or finished and still in the list).
#[derive(Clone, Debug, PartialEq)]
pub struct Running {
    /// Identifies this run: a restart is a new id.
    pub id: u32,
    pub name: String,
    /// When it started, in seconds on the animator's clock, moved forward by the time it has
    /// spent paused.
    pub started: f64,
    /// When it was paused, while it is.
    pub paused_at: Option<f64>,
}

impl Running {
    /// Seconds into its time (delay included) at `now`: frozen while paused.
    pub fn elapsed(&self, now: f64) -> f64 {
        self.paused_at.unwrap_or(now) - self.started
    }
}

/// What a change of the node's animation list did.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Changes {
    /// The ids of the animations that started.
    pub started: Vec<u32>,
    /// The animations that left the list, with how far they were (seconds).
    pub stopped: Vec<(Running, f64)>,
    /// A play state changed.
    pub toggled: bool,
}

impl Changes {
    pub fn any(&self) -> bool {
        !self.started.is_empty() || !self.stopped.is_empty() || self.toggled
    }
}

/// The animations of one node, in `animation-name` order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Animations {
    pub running: Vec<Running>,
}

impl Animations {
    pub fn is_empty(&self) -> bool {
        self.running.is_empty()
    }

    /// The node's animation list is `declared` now (CSS Animations 1 §3.2, CSS Animations 2
    /// §4.1): an animation whose name is still in the list keeps running from where it is, a
    /// name that is new starts, one that left stops. A name listed twice is two animations,
    /// matched from the end of the list. `next_id` gives the ids of new runs.
    pub fn update(&mut self, declared: &[AnimationItem], now: f64, next_id: &mut u32) -> Changes {
        if self.running.len() == declared.len()
            && self
                .running
                .iter()
                .zip(declared)
                .all(|(r, d)| r.name == d.name && r.paused_at.is_some() == d.paused)
        {
            return Changes::default();
        }
        let mut old = std::mem::take(&mut self.running);
        let mut changes = Changes::default();
        let mut next: Vec<Option<Running>> = vec![None; declared.len()];
        for (i, item) in declared.iter().enumerate().rev() {
            // The last existing animation of this name not yet taken.
            if let Some(at) = old.iter().rposition(|r| r.name == item.name) {
                let mut r = old.remove(at);
                match (r.paused_at, item.paused) {
                    (None, true) => {
                        r.paused_at = Some(now);
                        changes.toggled = true;
                    }
                    (Some(at), false) => {
                        // The time spent paused doesn't count.
                        r.started += now - at;
                        r.paused_at = None;
                        changes.toggled = true;
                    }
                    _ => {}
                }
                next[i] = Some(r);
            }
        }
        for (i, item) in declared.iter().enumerate() {
            if next[i].is_none() {
                let id = *next_id;
                *next_id = next_id.wrapping_add(1).max(1);
                changes.started.push(id);
                next[i] = Some(Running {
                    id,
                    name: item.name.clone(),
                    started: now,
                    paused_at: item.paused.then_some(now),
                });
            }
        }
        changes.stopped = old
            .into_iter()
            .map(|r| {
                let elapsed = r.elapsed(now);
                (r, elapsed)
            })
            .collect();
        self.running = next.into_iter().flatten().collect();
        changes
    }
}

/// When an animation of `item`'s timing ends, in seconds from its start (delay included);
/// `None` for an infinite one.
pub fn active_end(item: &AnimationItem) -> Option<f64> {
    if item.iterations < 0.0 {
        return None;
    }
    Some(
        f64::from(item.delay) / 1000.0
            + f64::from(item.duration) / 1000.0 * f64::from(item.iterations),
    )
}

#[cfg(test)]
mod tests {
    use css_schema::motion::{AnimationDirection, Composition, FillMode};

    use super::*;
    use crate::wire::Curve;

    fn n(v: f32) -> StyleValue {
        StyleValue::Number(v)
    }

    fn frame(offset: f32, values: &[(StyleProp, f32)]) -> ResolvedFrame {
        ResolvedFrame {
            offset,
            easing: None,
            values: values.iter().map(|(p, v)| (*p, n(*v))).collect(),
        }
    }

    fn item(name: &str, paused: bool) -> AnimationItem {
        AnimationItem {
            name: name.to_owned(),
            duration: 1000.0,
            delay: 0.0,
            iterations: 1.0,
            direction: AnimationDirection::Normal,
            fill: FillMode::None,
            paused,
            easing: Easing::Ease,
            composition: Composition::Replace,
        }
    }

    const O: StyleProp = StyleProp::Opacity;
    const W: StyleProp = StyleProp::OutlineWidth;

    #[test]
    fn tracks_by_style_with_implicit_ends() {
        // @keyframes k { 50% { opacity: 0.2 } to { opacity: 1; outline-width: 4px } }
        let frames = [frame(0.5, &[(O, 0.2)]), frame(1.0, &[(O, 1.0), (W, 4.0)])];
        let t = tracks(&frames, &Easing::Linear);
        assert_eq!(t.len(), 2);
        assert_eq!(t[0].style, O);
        let offsets: Vec<_> = t[0]
            .frames
            .iter()
            .map(|f| (f.offset, f.value.clone()))
            .collect();
        assert_eq!(
            offsets,
            [(0.0, None), (0.5, Some(n(0.2))), (1.0, Some(n(1.0)))]
        );
        assert_eq!(t[1].style, W);
        let offsets: Vec<_> = t[1]
            .frames
            .iter()
            .map(|f| (f.offset, f.value.clone()))
            .collect();
        assert_eq!(offsets, [(0.0, None), (1.0, Some(n(4.0)))]);
        // Every segment takes the animation's easing.
        assert!(
            t[0].frames
                .iter()
                .all(|f| f.curve == Curve::Cubic([0.0, 0.0, 1.0, 1.0]))
        );
    }

    #[test]
    fn frames_sort_and_merge_by_offset() {
        // Out of order, and 0% twice: the later one wins the style both set.
        let mut a = frame(0.0, &[(O, 0.1), (W, 1.0)]);
        a.easing = Some(Easing::EaseIn);
        let frames = [frame(1.0, &[(O, 1.0)]), a, frame(0.0, &[(O, 0.3)])];
        let t = tracks(&frames, &Easing::Linear);
        let o: Vec<_> = t[0]
            .frames
            .iter()
            .map(|f| (f.offset, f.value.clone()))
            .collect();
        assert_eq!(o, [(0.0, Some(n(0.3))), (1.0, Some(n(1.0)))]);
        // The first block's easing stays where the later one names none.
        assert_eq!(t[0].frames[0].curve, Curve::Cubic([0.42, 0.0, 1.0, 1.0]));
        // The other style has only its `from`: an implicit `to`.
        let w: Vec<_> = t[1]
            .frames
            .iter()
            .map(|f| (f.offset, f.value.clone()))
            .collect();
        assert_eq!(w, [(0.0, Some(n(1.0))), (1.0, None)]);
    }

    #[test]
    fn a_spring_segment_is_points() {
        let mut a = frame(0.0, &[(O, 0.0)]);
        a.easing = Some(Easing::Spring(0.4));
        let t = tracks(&[a, frame(1.0, &[(O, 1.0)])], &Easing::Linear);
        assert!(matches!(&t[0].frames[0].curve, Curve::Points(p) if p.len() > 10));
    }

    #[test]
    fn names_start_stay_and_stop() {
        let mut a = Animations::default();
        let mut id = 1;
        let c = a.update(&[item("spin", false), item("fade", false)], 10.0, &mut id);
        assert_eq!(c.started, [1, 2]);
        assert!(c.stopped.is_empty());
        // `fade` leaves, `pop` comes; `spin` keeps its run.
        let c = a.update(&[item("spin", false), item("pop", false)], 10.5, &mut id);
        assert_eq!(c.started, [3]);
        assert_eq!(c.stopped.len(), 1);
        assert_eq!(c.stopped[0].0.name, "fade");
        assert_eq!(c.stopped[0].1, 0.5);
        assert_eq!(
            a.running
                .iter()
                .map(|r| (r.id, r.name.as_str()))
                .collect::<Vec<_>>(),
            [(1, "spin"), (3, "pop")]
        );
        assert_eq!(a.running[0].elapsed(10.5), 0.5);
        // The same list: nothing happens.
        let c = a.update(&[item("spin", false), item("pop", false)], 11.0, &mut id);
        assert!(!c.any());
        // A name must leave and come back to restart.
        a.update(&[item("pop", false)], 11.0, &mut id);
        let c = a.update(&[item("spin", false), item("pop", false)], 12.0, &mut id);
        assert_eq!(c.started, [4]);
        assert_eq!(a.running[0].elapsed(12.0), 0.0);
    }

    #[test]
    fn a_reordered_list_keeps_its_runs() {
        let mut a = Animations::default();
        let mut id = 1;
        a.update(&[item("a", false), item("b", false)], 0.0, &mut id);
        let c = a.update(&[item("b", false), item("a", false)], 1.0, &mut id);
        assert!(!c.any());
        assert_eq!(a.running.iter().map(|r| r.id).collect::<Vec<_>>(), [2, 1]);
    }

    #[test]
    fn a_name_twice_is_two_animations() {
        let mut a = Animations::default();
        let mut id = 1;
        a.update(&[item("a", false)], 0.0, &mut id);
        // The existing one is the last of the name; the new one comes before it.
        let c = a.update(&[item("a", false), item("a", false)], 1.0, &mut id);
        assert_eq!(c.started, [2]);
        assert_eq!(a.running.iter().map(|r| r.id).collect::<Vec<_>>(), [2, 1]);
    }

    #[test]
    fn pausing_freezes_the_time() {
        let mut a = Animations::default();
        let mut id = 1;
        a.update(&[item("a", false)], 0.0, &mut id);
        let c = a.update(&[item("a", true)], 0.4, &mut id);
        assert!(c.toggled && c.started.is_empty());
        assert_eq!(a.running[0].elapsed(5.0), 0.4);
        let c = a.update(&[item("a", false)], 5.0, &mut id);
        assert!(c.toggled);
        assert!((a.running[0].elapsed(5.1) - 0.5).abs() < 1e-9);
        // Started paused: at its beginning until it runs.
        let mut b = Animations::default();
        b.update(&[item("b", true)], 3.0, &mut id);
        assert_eq!(b.running[0].elapsed(9.0), 0.0);
    }

    #[test]
    fn when_an_animation_ends() {
        let mut i = item("a", false);
        i.delay = 200.0;
        i.iterations = 2.5;
        assert_eq!(active_end(&i), Some(0.2 + 2.5));
        i.iterations = -1.0;
        assert_eq!(active_end(&i), None);
    }
}
