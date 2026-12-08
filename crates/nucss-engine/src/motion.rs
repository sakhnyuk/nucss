//! Motion: CSS transitions and animations. The decisions are `css-motion`'s; this module ties
//! them to the layout nodes — the host's animator (`nuc_set_animator`), the clock, a node's
//! motion state — and hands a node's motion records to the animator immediately before the
//! paint batch they belong to.
//!
//! A host that registers no animator gets no records: every change goes out as plain paint and
//! nothing animates. A stylesheet that declares no motion never enters this module from the
//! restyle pass (`Motion::sheet`), and a node whose rules declare none costs one branch
//! (`css::take_style`).

use std::borrow::Cow;
use std::ffi::{c_char, c_void};
use std::rc::Rc;

use css_motion::animations::{Animations, ResolvedFrame};
use css_motion::{Decision, Declared, Record, Transitions};
use css_paint::StyleValue;
use css_values::Lens;
use css_vars::Vars;
use css_schema::{Easing, Style as Decl, StyleKind, StyleProp};

use crate::node::{self, Node};

type PaintList = Vec<(StyleProp, StyleValue)>;

/// A host's animator. `motion` is addressed as the registered painter is: by the node's owner
/// (`nuc_set_animator`) or by the node (`nuc_set_node_animator`).
#[derive(Clone, Copy)]
pub(crate) struct Animator {
    /// Seconds on a monotonic clock.
    pub(crate) now: unsafe extern "C" fn() -> f64,
    pub(crate) motion: MotionHook,
    /// Asks for `nuc_motion_tick`: mode 0 no longer, 1 every display frame, 2 once in `delay`
    /// seconds.
    pub(crate) schedule: unsafe extern "C" fn(u8, f64),
    /// A motion event of a node that listens: its kind (one `event` bit), the property's or
    /// the animation's name, and the event's elapsed time in seconds.
    pub(crate) event: Option<EventHook>,
}

/// The hook that receives motion events.
pub(crate) type EventHook = unsafe extern "C" fn(*mut Node, u8, *const c_char, usize, f64);

/// Motion event kinds: the bits of `NUCMotionEvent` (the header).
pub(crate) mod event {
    pub(crate) const TRANSITION_RUN: u8 = 1;
    pub(crate) const TRANSITION_START: u8 = 2;
    pub(crate) const TRANSITION_END: u8 = 4;
    pub(crate) const TRANSITION_CANCEL: u8 = 8;
    pub(crate) const ANIMATION_START: u8 = 16;
    pub(crate) const ANIMATION_ITERATION: u8 = 32;
    pub(crate) const ANIMATION_END: u8 = 64;
    pub(crate) const ANIMATION_CANCEL: u8 = 128;
    pub(crate) const TRANSITIONS: u8 = 15;
    pub(crate) const ANIMATIONS: u8 = 240;
}

/// A motion event of a node that waits for its time. The engine times events by its clock and
/// sends them from a tick, never from inside a style change: a listener may change styles.
#[derive(Clone, Debug)]
struct Due {
    /// When, clock seconds.
    at: f64,
    kind: u8,
    /// A transition's style, or an animation's run.
    style: Option<StyleProp>,
    animation: u32,
    /// What the listener gets: the CSS property or the animation's name.
    name: String,
    /// The event's elapsed time, seconds.
    elapsed: f64,
}

/// How an animator receives a node's records.
#[derive(Clone, Copy)]
pub(crate) enum MotionHook {
    /// By the node's owner, the context it gave `NLSetFrameCallback`.
    Owner(unsafe extern "C" fn(*mut c_void, *const u8, usize)),
    /// By the node; `false` when the host found no view for it: the records wait with the
    /// paint.
    Node(unsafe extern "C" fn(*mut Node, *const u8, usize) -> bool),
}

/// `schedule` modes.
pub(crate) mod tick {
    pub(crate) const OFF: u8 = 0;
    pub(crate) const EVERY_FRAME: u8 = 1;
    pub(crate) const ONCE: u8 = 2;
}

/// The engine's motion state.
#[derive(Default)]
pub(crate) struct Motion {
    pub(crate) animator: Option<Animator>,
    /// The stylesheet declares motion somewhere (a `transition-*` or `animation-*`
    /// declaration, an `@keyframes`, an `@starting-style` rule): only then does a cascade look
    /// for a node's motion declarations.
    pub(crate) sheet: bool,
    /// The clock's time for this pass, read once.
    now: Option<f64>,
    /// The time of the tick being handled: every pass inside it (the layout it asks for) takes
    /// place at that time, which for a display link is the frame's, a little ahead of the clock.
    tick: Option<f64>,
    /// The nodes that hold a value for later (a discrete transition before its flip).
    holding: Vec<*mut Node>,
    /// The nodes whose layout properties transition: laid out at every frame.
    pub(crate) animating: Vec<*mut Node>,
    /// What the engine last asked the host's clock for.
    scheduled: Scheduled,
    /// The id of the next animation that starts.
    next_animation: u32,
    /// Receives motion events when set (`nuc_set_motion_listener`), before the animator's own
    /// hook.
    pub(crate) listener: Option<EventHook>,
}

impl Motion {
    pub(crate) fn holding_len(&self) -> usize {
        self.holding.len()
    }

    /// Whether a style change can start motion at all.
    pub(crate) fn active(&self) -> bool {
        self.animator.is_some()
    }

    /// The time of this pass on the animator's clock.
    pub(crate) fn now(&mut self) -> f64 {
        if let Some(t) = self.tick.or(self.now) {
            return t;
        }
        // SAFETY: the animator registered this function to be called on this thread.
        let t = self.animator.map_or(0.0, |a| unsafe { (a.now)() });
        self.now = Some(t);
        t
    }

    /// A new pass: the clock is read again.
    pub(crate) fn begin_pass(&mut self) {
        self.now = None;
    }
}

/// What the engine asked the host's clock for (`Animator::schedule`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Scheduled {
    #[default]
    Off,
    /// A tick at every display frame.
    Frames,
    /// One tick at this time (clock seconds).
    Once(f64),
}

/// A node's motion state; a node without motion has none.
#[derive(Clone, Debug, Default)]
pub(crate) struct NodeMotion {
    /// Its `transition-*` and `animation-*` declarations (shared with its cascaded style), when
    /// they can run anything and a host plays motion.
    pub(crate) declared: Option<Rc<Declared>>,
    /// What its box paint came from before the style changes since the last box paint
    /// (`CssNode::paint_input` then): only what a change changed transitions.
    pub(crate) input_before: Option<Rc<crate::css::PaintInput>>,
    /// Its next box paint is the first of a node styled for the first time: it has no
    /// before-change style, so nothing of it transitions.
    pub(crate) first_box: bool,
    /// The events its component listens to (`NUCMotionEvent` bits).
    pub(crate) events: u8,
    pub(crate) transitions: Transitions,
    /// Its keyframe animations, in `animation-name` order.
    pub(crate) animations: Animations,
    /// The `@keyframes` of its animations, resolved for its style (shared with it).
    pub(crate) keyframes: Option<Rc<Keyframes>>,
    /// The animations the host was last sent, without their elapsed times.
    sent: Vec<css_motion::Animation>,
    /// The `declared`, `keyframes`, and box geometry `sent` was last built from, so unchanged
    /// rebuilds return early.
    sent_declared: Option<Rc<Declared>>,
    sent_keyframes: Option<Rc<Keyframes>>,
    sent_geom: Option<css_paint::Geom>,
    /// Its animations must be built (again) once its box is known.
    pub(crate) animations_due: bool,
    /// Records for the animator, delivered before the node's next paint batch.
    pub(crate) records: Vec<Record>,
    /// Records a node animator did not take (it had no view for the node yet), and the clock's
    /// time they are right for: they go out again before the newer ones, moved on by the time
    /// they waited.
    kept: Vec<Record>,
    kept_at: f64,
    /// Values the host gets later: a style, its value, and when (clock seconds).
    held: Vec<(StyleProp, StyleValue, f64)>,
    /// Its `@starting-style` values, kept from its style to its first paint in its box.
    pub(crate) enter: Option<Rc<crate::css::Starting>>,
    /// It is `display: none` by its style and still laid out as this display until then (clock
    /// seconds): a `display` transition (`allow-discrete`) keeps a leaving box for its time.
    display_hold: Option<(f64, taffy::Display)>,
    /// It is not rendered (`display: none`, the hold over): nothing of it transitions or
    /// animates.
    pub(crate) hidden: bool,
    /// The layout style its CSS says, while layout properties of it transition: it is laid out
    /// with a copy in flight (`motion_layout`).
    pub(crate) layout_target: Option<Rc<taffy::Style>>,
    /// Bitmask of the 27 `LAYOUT` properties written into the reusable in-flight `taffy::Style`
    /// on the previous frame (`motion_layout`).
    pub(crate) layout_written: u32,
    /// Whether `CssNode::computed` is an in-flight copy derived directly from `layout_target`
    /// (differs only in `layout_written` fields) and can be mutated in place on the next tick.
    pub(crate) layout_reusable: bool,
    /// The `calc()`s of its style in flight, in the engine's table: values between a length
    /// and a percentage. Its own, beside those of its cascaded style (`CssNode::calcs`).
    pub(crate) layout_calcs: Vec<u32>,
    /// Its index in `Motion::animating` while its layout or text metrics need a frame at every
    /// display frame.
    pub(crate) layout_listed: Option<usize>,
    pub(crate) layout_frames: bool,
    pub(crate) metric_frames: bool,
    /// Its computed `font-size`, `line-height` and `letter-spacing` as its CSS says them (its
    /// cascade without the values in flight), while its declarations can put one in motion.
    pub(crate) metric_last: Option<Rc<crate::motion_metrics::Metrics>>,
    /// The text metrics of it in flight, as declarations its cascade takes where CSS puts
    /// animations (`motion_metrics`).
    pub(crate) metrics: Vec<Decl>,
    /// When a keyframe animation of a text metric leaves its delay (clock seconds).
    pub(crate) metric_wake: Option<f64>,
    /// When a keyframe animation of its layout leaves its delay (clock seconds): the engine
    /// wakes for it then.
    pub(crate) layout_wake: Option<f64>,
    /// The layout fields an `!important` declaration of it sets (`style::field` bits), while
    /// its layout is in motion: no animation overrides them.
    pub(crate) layout_important: u64,
    /// Declarations of the key frames that show now and can't be written into a style in
    /// flight (`auto`, a keyword): the node's cascade takes them where CSS puts animations.
    pub(crate) overrides: Vec<Decl>,
    /// They changed in the style change being made: the cascade runs once more with them.
    pub(crate) overrides_due: bool,
    /// Its motion events that wait for their time (only while its component listens).
    due: Vec<Due>,
    /// Its index in `Motion::holding` while the engine must wake for it.
    listed: Option<usize>,
    /// It is on the paint queue for its records alone, with no pending paint.
    pub(crate) queued: bool,
}

impl NodeMotion {
    /// A transition of `prop` was decided on at `now`: `before` is the start and delay of the
    /// one that ran until then, if one did. Queues what CSS Transitions 2 §6 sends: `cancel`
    /// for one that was replaced or dropped, `run`, `start` and `end` for a new one.
    pub(crate) fn note_transition(
        &mut self,
        prop: StyleProp,
        before: Option<(f64, f64)>,
        now: f64,
    ) {
        if self.events & event::TRANSITIONS == 0 {
            return;
        }
        let Some(name) = prop.name() else { return };
        let running = self.transitions.running.iter().find(|r| r.prop == prop);
        // The same transition goes on: nothing happened.
        if let (Some((created, _)), Some(r)) = (before, running)
            && r.created == created
        {
            return;
        }
        self.due.retain(|d| d.style != Some(prop) || d.at <= now);
        let mut push = |kind: u8, at: f64, elapsed: f64| {
            self.due.push(Due {
                at,
                kind,
                style: Some(prop),
                animation: 0,
                name: name.to_owned(),
                elapsed,
            });
        };
        if let Some((created, delay)) = before {
            push(
                event::TRANSITION_CANCEL,
                now,
                (now - created - delay).max(0.0),
            );
        }
        if let Some(r) = running {
            // A negative delay starts it that far in.
            let skipped = (-r.delay).max(0.0).min(r.duration);
            push(event::TRANSITION_RUN, now, skipped);
            push(
                event::TRANSITION_START,
                r.created + r.delay.max(0.0),
                skipped,
            );
            push(event::TRANSITION_END, r.end(), r.duration);
        }
    }

    /// The start and delay of the running transition of `prop`, for [`Self::note_transition`].
    pub(crate) fn transition_of(&self, prop: StyleProp) -> Option<(f64, f64)> {
        self.transitions
            .running
            .iter()
            .find(|r| r.prop == prop)
            .map(|r| (r.created, r.delay))
    }

    /// Queues the events to come of its animations at `now` (CSS Animations 1 §4): for each one
    /// that runs, its start if its delay isn't over, the end of the iteration it is in, and its
    /// end. Called when the list changes and when an iteration ends.
    fn arm_animations(&mut self, now: f64) {
        self.due.retain(|d| d.animation == 0 || d.at <= now);
        if self.events & event::ANIMATIONS == 0 || self.hidden {
            return;
        }
        let Some(declared) = self.declared.clone() else {
            return;
        };
        let mut next: Vec<Due> = Vec::new();
        for (item, run) in declared.animations.iter().zip(&self.animations.running) {
            if run.paused_at.is_some() {
                continue;
            }
            let (delay, duration) = (
                f64::from(item.delay) / 1000.0,
                f64::from(item.duration) / 1000.0,
            );
            let iterations = f64::from(item.iterations);
            let elapsed = run.elapsed(now);
            let mut push = |kind: u8, after: f64, at_elapsed: f64| {
                next.push(Due {
                    at: now + after,
                    kind,
                    style: None,
                    animation: run.id,
                    name: item.name.clone(),
                    elapsed: at_elapsed,
                });
            };
            let begin = delay.max(0.0);
            if elapsed < begin || (elapsed == begin && run.started + begin >= now) {
                push(event::ANIMATION_START, begin - elapsed, (-delay).max(0.0));
            }
            let end = css_motion::animations::active_end(item);
            if duration > 0.0 {
                // The end of the iteration it is in, unless that is its end.
                let k = ((elapsed - delay) / duration).floor().max(0.0) + 1.0;
                if iterations < 0.0 || k < iterations {
                    push(
                        event::ANIMATION_ITERATION,
                        delay + k * duration - elapsed,
                        k * duration,
                    );
                }
            }
            if let Some(end) = end
                && end > elapsed
            {
                push(event::ANIMATION_END, end - elapsed, duration * iterations);
            }
        }
        // What is already due and waits for the tick stays as it is.
        for d in next {
            if !self
                .due
                .iter()
                .any(|w| w.animation == d.animation && w.kind == d.kind)
            {
                self.due.push(d);
            }
        }
    }
}

impl NodeMotion {
    /// Whether the engine must wake for it at some time: a value held for later, a leaving
    /// box, an event to send, an animation of its layout in its delay.
    fn holds(&self) -> bool {
        !self.held.is_empty()
            || self.display_hold.is_some()
            || !self.due.is_empty()
            || self.layout_wake.is_some()
            || self.metric_wake.is_some()
    }

    /// Whether a keyframe animation of it animates a layout property (running, paused or
    /// finished: one in its list).
    pub(crate) fn animates_layout(&self) -> bool {
        !self.hidden
            && !self.animations.is_empty()
            && self.keyframes.as_ref().is_some_and(|k| k.has_layout())
    }

    /// Nothing in it: the node goes back to having no motion state.
    fn is_empty(&self) -> bool {
        self.declared.is_none()
            && self.input_before.is_none()
            && !self.first_box
            && self.events == 0
            && self.animations.is_empty()
            && self.keyframes.is_none()
            && self.sent.is_empty()
            && self.sent_declared.is_none()
            && self.sent_keyframes.is_none()
            && !self.animations_due
            && self.transitions.is_empty()
            && self.records.is_empty()
            && self.kept.is_empty()
            && self.held.is_empty()
            && self.enter.is_none()
            && self.display_hold.is_none()
            && !self.hidden
            && self.layout_target.is_none()
            && self.layout_calcs.is_empty()
            && self.layout_listed.is_none()
            && !self.layout_frames
            && !self.metric_frames
            && self.metric_last.is_none()
            && self.metrics.is_empty()
            && self.metric_wake.is_none()
            && self.layout_wake.is_none()
            && self.overrides.is_empty()
            && !self.overrides_due
            && self.due.is_empty()
            && self.listed.is_none()
    }
}

/// Whether a stylesheet declares motion anywhere.
pub(crate) fn sheet_declares(sheet: &css_schema::StyleSheet) -> bool {
    !sheet.keyframes.is_empty()
        || sheet.rules.iter().any(|r| {
            r.starting
                || r.decls
                    .iter()
                    .filter_map(|d| d.known())
                    .any(|d| matches!(d.prop().kind(), StyleKind::Transition | StyleKind::Motion))
        })
}

/// Registers (or with `None` removes) the host's animator.
pub(crate) fn set_animator(animator: Option<Animator>) {
    crate::css::ENGINE.with(|e| {
        let motion = &mut e.borrow_mut().motion;
        if motion.animator.is_some() != animator.is_some() {
            motion.scheduled = Scheduled::Off;
        }
        motion.animator = animator;
    });
}

pub(crate) fn animator() -> Option<Animator> {
    crate::css::ENGINE.with(|e| e.borrow().motion.animator)
}

/// Sets which motion events a node's component listens to.
///
/// # Safety
///
/// `n` is live, on this thread.
pub(crate) unsafe fn set_events(n: *mut Node, mask: u8) {
    // SAFETY: the caller's contract.
    let css = &mut unsafe { node::at(n) }.css;
    if mask == 0 && css.motion.is_none() {
        return;
    }
    css.motion.get_or_insert_default().events = mask;
    settle(css);
}

/// A style change gave the node these motion declarations (`None`: none that can run).
pub(crate) fn set_declared(css: &mut node::CssNode, declared: Option<&Rc<Declared>>) {
    match (declared, css.motion.as_mut()) {
        // The same declarations as before (a shared cascaded style): nothing to replace.
        (Some(d), Some(m)) if m.declared.as_ref().is_some_and(|old| Rc::ptr_eq(old, d)) => {}
        (Some(d), _) => css.motion.get_or_insert_default().declared = Some(Rc::clone(d)),
        (None, Some(m)) => {
            m.declared = None;
            settle(css);
        }
        (None, None) => {}
    }
}

/// Drops a node's motion state when nothing is left in it.
pub(crate) fn settle(css: &mut node::CssNode) {
    if css.motion.as_ref().is_some_and(|m| m.is_empty()) {
        css.motion = None;
    }
}

/// In a style change of node `n`: decides the transitions of its changed visual styles (CSS
/// Transitions 1 §3). `changes` is the diff of its new visual styles against `before`, what it
/// was last told; `whole` says the diff covers every visual style of the node (not the part of
/// a node whose other styles wait for its box), so transitions no transition-property matches
/// any more are cancelled too. Returns the changes that go to the painter now; the others are
/// held, and their records wait in the node's motion state.
///
/// The caller checked that the node has motion declarations or motion state, and that an
/// animator is registered.
pub(crate) fn style_changed(
    motion: &mut Motion,
    css: &mut node::CssNode,
    n: *mut Node,
    declared: Option<&Rc<Declared>>,
    before: &[(StyleProp, StyleValue)],
    changes: PaintList,
    whole: bool,
) -> PaintList {
    // No style of it changed and none transitions: nothing to decide, start or cancel.
    if changes.is_empty()
        && css
            .motion
            .as_ref()
            .is_none_or(|m| m.transitions.running.is_empty())
    {
        return changes;
    }
    let now = motion.now();
    let state = css.motion.get_or_insert_default();
    let declared = declared.map(|d| &**d);
    let mut out = PaintList::with_capacity(changes.len());
    let mut changed = Vec::with_capacity(changes.len());
    state.transitions.prune(now);
    for (prop, after) in changes {
        changed.push(prop);
        // A text metric is decided on the node's computed value and stepped through its
        // cascade (`motion_metrics`): a label's paint of it is plain paint, frame by frame.
        if css_motion::interp::is_metric(prop) {
            out.push((prop, after));
            continue;
        }
        let old = before
            .iter()
            .find(|(p, _)| *p == prop)
            .map_or(&StyleValue::Null, |(_, v)| v);
        let before_running = state
            .transitions
            .running
            .iter()
            .find(|r| r.prop == prop)
            .map(|r| ((r.created, r.delay), !r.discrete));
        let before_it = before_running.map(|(b, _)| b);
        let was_running = before_it.is_some();
        let was_continuous = before_running.is_some_and(|(_, c)| c);
        let decision = state.transitions.change(declared, prop, old, &after, now);
        state.note_transition(prop, before_it, now);
        match decision {
            Decision::Jump => {
                state.held.retain(|(p, _, _)| *p != prop);
                // A paint record alone leaves a running animation be: a cancelled one is said.
                if was_running {
                    state.records.push(Record::Cancel(prop));
                }
                out.push((prop, after));
            }
            Decision::Start(t) => {
                state.held.retain(|(p, _, _)| *p != prop);
                state.records.push(Record::Transition(t));
                out.push((prop, after));
            }
            Decision::Hold { at } => {
                state.held.retain(|(p, _, _)| *p != prop);
                // A discrete flip replacing a running continuous transition must cancel the
                // compositor's running animation first.
                if was_continuous {
                    state.records.push(Record::Cancel(prop));
                }
                state.held.push((prop, after, at));
            }
            Decision::Nothing => {
                state.held.retain(|(p, _, _)| *p != prop);
            }
            Decision::Kept => {}
        }
    }
    if whole {
        if !changed.windows(2).all(|w| w[0].code() <= w[1].code()) {
            changed.sort_by_key(|p| p.code());
        }
        let before_all: Vec<(StyleProp, (f64, f64))> = state
            .transitions
            .running
            .iter()
            .map(|r| (r.prop, (r.created, r.delay)))
            .collect();
        for (prop, pending) in state.transitions.unmatched(declared, &changed, now) {
            let before_it = before_all.iter().find(|(p, _)| *p == prop).map(|(_, b)| *b);
            state.note_transition(prop, before_it, now);
            state.held.retain(|(p, _, _)| *p != prop);
            match pending {
                // A discrete transition cancelled before its flip: its value now.
                Some(value) => out.push((prop, value)),
                // A layout property is the engine's own: the host has no animation of it.
                None if css_motion::interp::engine_steps(prop) => {}
                None => state.records.push(Record::Cancel(prop)),
            }
        }
    }
    settle(css);
    track_holding(motion, css, n);
    out.sort_by_key(|(p, _)| p.code());
    out
}

/// Removes `n` at `idx` from `motion.animating` in O(1) with `swap_remove`, updating the
/// swapped node's stored index.
///
/// # Safety
///
/// `motion.animating[idx] == n`, and every other node on `motion.animating` is distinct from `n`
/// and live on this thread (not currently mutably borrowed).
unsafe fn remove_animating_at(motion: &mut Motion, n: *mut Node, idx: usize) {
    debug_assert_eq!(motion.animating.get(idx).copied(), Some(n));
    motion.animating.swap_remove(idx);
    if let Some(&moved) = motion.animating.get(idx) {
        debug_assert_ne!(moved, n);
        // SAFETY: `moved` is a distinct live node on `motion.animating`.
        if let Some(other) = unsafe { node::at(moved) }.css.motion.as_mut() {
            debug_assert_eq!(other.layout_listed, Some(motion.animating.len()));
            other.layout_listed = Some(idx);
        }
    }
}

/// Removes `n` at `idx` from `motion.holding` in O(1) with `swap_remove`, updating the swapped
/// node's stored index.
///
/// # Safety
///
/// `motion.holding[idx] == n`, and every other node on `motion.holding` is distinct from `n` and
/// live on this thread (not currently mutably borrowed).
unsafe fn remove_holding_at(motion: &mut Motion, n: *mut Node, idx: usize) {
    debug_assert_eq!(motion.holding.get(idx).copied(), Some(n));
    motion.holding.swap_remove(idx);
    if let Some(&moved) = motion.holding.get(idx) {
        debug_assert_ne!(moved, n);
        // SAFETY: `moved` is a distinct live node on `motion.holding`.
        if let Some(other) = unsafe { node::at(moved) }.css.motion.as_mut() {
            debug_assert_eq!(other.listed, Some(motion.holding.len()));
            other.listed = Some(idx);
        }
    }
}

/// Keeps the engine's list of nodes that get a frame at every display frame in step with the
/// node: it is on it exactly while its layout or its text metrics need frames, tracked by its
/// index for O(1) insertion and removal.
pub(crate) fn list_frames(motion: &mut Motion, state: &mut NodeMotion, n: *mut Node) {
    let on = state.layout_frames || state.metric_frames;
    match (on, state.layout_listed) {
        (true, None) => {
            debug_assert!(!motion.animating.contains(&n));
            let idx = motion.animating.len();
            motion.animating.push(n);
            state.layout_listed = Some(idx);
        }
        (false, Some(idx)) => {
            state.layout_listed = None;
            // SAFETY: `n` is live at `idx`, and any swapped node is distinct from `n`.
            unsafe { remove_animating_at(motion, n, idx) };
        }
        _ => {}
    }
}

/// Keeps the list of nodes the engine must wake for in step with a node's state. A node is on
/// the list exactly while its state holds its index (`listed`), and its state stays while it is.
pub(crate) fn track_holding(motion: &mut Motion, css: &mut node::CssNode, n: *mut Node) {
    let Some(m) = css.motion.as_mut() else {
        return;
    };
    let holds = m.holds();
    match (holds, m.listed) {
        (true, None) => {
            debug_assert!(!motion.holding.contains(&n));
            let idx = motion.holding.len();
            motion.holding.push(n);
            m.listed = Some(idx);
        }
        (false, Some(idx)) => {
            m.listed = None;
            // SAFETY: `n` is live at `idx`, and any swapped node is distinct from `n`.
            unsafe { remove_holding_at(motion, n, idx) };
            settle(css);
        }
        _ => {}
    }
}

/// A node starts being rendered (its first style, or back from `display: none`) and has
/// `@starting-style` values: they are its before-change style (CSS Transitions 2 §3.3). `start`
/// is its visual styles with the starting rules applied, `list` without them. Each style that
/// differs and has a transition starts one from its starting value; returns those styles with
/// their values, which must be in the paint batch.
pub(crate) fn entered(
    motion: &mut Motion,
    css: &mut node::CssNode,
    declared: Option<&Rc<Declared>>,
    start: &[(StyleProp, StyleValue)],
    list: &[(StyleProp, StyleValue)],
) -> PaintList {
    let now = motion.now();
    let state = css.motion.get_or_insert_default();
    let declared = declared.map(|d| &**d);
    let mut out = PaintList::new();
    for (prop, after) in css_paint::diff(start, list) {
        let before = start
            .iter()
            .find(|(p, _)| *p == prop)
            .map_or(&StyleValue::Null, |(_, v)| v);
        let decision = state
            .transitions
            .change(declared, prop, before, &after, now);
        if matches!(decision, Decision::Start(_)) {
            state.note_transition(prop, None, now);
        }
        match decision {
            Decision::Start(mut t) => {
                t.from = Some(before.clone());
                state.records.push(Record::Transition(t));
                out.push((prop, after));
            }
            // A discrete value would have to be shown at its start first: it shows its own.
            Decision::Hold { .. } => state.transitions.forget(prop),
            Decision::Jump | Decision::Nothing | Decision::Kept => {}
        }
    }
    settle(css);
    out
}

/// The layout style a node is laid out with when its style says `target`: the same, except
/// that a node going to `display: none` with a `display` transition (`transition: display 300ms
/// allow-discrete`) keeps its display until the transition's time has passed (CSS Display 4
/// §2.3: `display` stays for the whole duration when it animates to `none`), so that its other
/// transitions are seen. `current` is the style it is laid out with now.
pub(crate) fn display_held(
    motion: &mut Motion,
    css: &mut node::CssNode,
    n: *mut Node,
    current: Option<&taffy::Style>,
    target: Option<Rc<taffy::Style>>,
) -> Option<Rc<taffy::Style>> {
    use taffy::Display;
    let Some(state) = css.motion.as_mut() else {
        return target;
    };
    let to_none = target.as_ref().is_some_and(|s| s.display == Display::None);
    // Rendered by its style, and not held: nothing to keep or to let go.
    if !to_none && state.display_hold.is_none() {
        return target;
    }
    let now = motion.now();
    let held = match (to_none, state.display_hold) {
        (false, _) => None,
        // Still in its time: the display it had.
        (true, Some((until, display))) if now < until => Some((until, display)),
        // Its time is over.
        (true, Some(_)) => None,
        (true, None) => {
            let shown = current.map(|s| s.display).filter(|d| *d != Display::None);
            let item = state
                .declared
                .as_ref()
                .and_then(|d| d.transition_for(StyleProp::Display))
                .filter(|t| t.discrete && t.combined() > 0.0);
            match (shown, item, state.hidden) {
                (Some(display), Some(t), false) => {
                    Some((now + f64::from(t.combined()) / 1000.0, display))
                }
                _ => None,
            }
        }
    };
    state.display_hold = held;
    let out = match (held, target) {
        (Some((_, display)), Some(style)) => {
            let mut kept = (*style).clone();
            kept.display = display;
            Some(Rc::new(kept))
        }
        (_, target) => target,
    };
    settle(css);
    track_holding(motion, css, n);
    out
}

/// The node is rendered or not, by the style it is laid out with. One that stops being rendered
/// loses its transitions (the host is told) and whatever was held for it.
pub(crate) fn set_hidden(motion: &mut Motion, css: &mut node::CssNode, n: *mut Node, hidden: bool) {
    let Some(state) = css.motion.as_mut() else {
        return;
    };
    if hidden == state.hidden {
        return;
    }
    let now = motion.now();
    if hidden && !state.hidden {
        let before_all: Vec<(StyleProp, (f64, f64))> = state
            .transitions
            .running
            .iter()
            .map(|r| (r.prop, (r.created, r.delay)))
            .collect();
        for prop in state.transitions.cancel_all() {
            if !css_motion::interp::engine_steps(prop) {
                state.records.push(Record::Cancel(prop));
            }
        }
        for (prop, before_it) in before_all {
            state.note_transition(prop, Some(before_it), now);
        }
        state.held.clear();
        state.enter = None;
    }
    state.hidden = hidden;
    settle(css);
    track_holding(motion, css, n);
}

/// Hands a node's motion records to the animator. `false`: the host found no view for the node
/// (a node animator), and the records stay, with the paint they belong to.
///
/// # Safety
///
/// `n` is live, on this thread, and `owner` is its frame owner; no engine borrow is held.
pub(crate) unsafe fn deliver(n: *mut Node, owner: *mut c_void) -> bool {
    // SAFETY: the caller's contract.
    let css = &mut unsafe { node::at(n) }.css;
    let Some(state) = css.motion.as_mut() else {
        return true;
    };
    if state.records.is_empty() && state.kept.is_empty() {
        return true;
    }
    let mut records = std::mem::take(&mut state.kept);
    let fresh = std::mem::take(&mut state.records);
    let Some(animator) = animator() else {
        settle(css);
        return true;
    };
    if !records.is_empty() {
        // Records that waited for the node's view say times relative to when they were made.
        let now = crate::css::ENGINE.with(|e| e.borrow_mut().motion.now());
        age(&mut records, ((now - state.kept_at) * 1000.0) as f32);
        // One list of animations per batch: a newer one replaces the one that waited.
        if fresh.iter().any(|r| matches!(r, Record::Animations(_))) {
            records.retain(|r| !matches!(r, Record::Animations(_)));
        }
    }
    records.extend(fresh);
    let bytes = css_motion::wire::encode(&records);
    // SAFETY: the animator registered these functions for exactly these calls.
    let found = unsafe {
        match animator.motion {
            MotionHook::Owner(f) => {
                f(owner, bytes.as_ptr(), bytes.len());
                true
            }
            MotionHook::Node(f) => f(n, bytes.as_ptr(), bytes.len()),
        }
    };
    if !found {
        state.kept_at = crate::css::ENGINE.with(|e| e.borrow_mut().motion.now());
        state.kept = records;
        return false;
    }
    settle(css);
    true
}

/// Moves records on by the `waited` ms they were kept for: a transition has that much less of
/// its delay left (or is that far in), a running animation is that much further.
fn age(records: &mut [Record], waited: f32) {
    if waited <= 0.0 {
        return;
    }
    for r in records {
        match r {
            Record::Transition(t) => t.delay -= waited,
            Record::Animations(list) => {
                for a in list.iter_mut().filter(|a| !a.paused) {
                    a.elapsed += waited;
                }
            }
            Record::Cancel(_) => {}
        }
    }
}

/// Whether a node has motion records waiting for delivery.
pub(crate) fn has_records(css: &node::CssNode) -> bool {
    css.motion
        .as_ref()
        .is_some_and(|m| !m.records.is_empty() || !m.kept.is_empty())
}

/// Before a node is destroyed: it leaves the engine's lists, and the `calc()`s of its style in
/// flight leave the table.
///
/// # Safety
///
/// `n` is live, on this thread.
pub(crate) unsafe fn forget(motion: &mut Motion, calcs: &mut css_values::Calcs, n: *mut Node) {
    // SAFETY: the caller's contract.
    let (listed, layout_listed) = if let Some(m) = unsafe { node::at(n) }.css.motion.as_mut() {
        calcs.release(std::mem::take(&mut m.layout_calcs));
        (m.listed.take(), m.layout_listed.take())
    } else {
        (None, None)
    };
    if let Some(idx) = listed {
        // SAFETY: `n` is live at `idx`, and its borrow above has ended.
        unsafe { remove_holding_at(motion, n, idx) };
    }
    if let Some(idx) = layout_listed {
        // SAFETY: `n` is live at `idx`, and its borrow above has ended.
        unsafe { remove_animating_at(motion, n, idx) };
    }
    debug_assert!(!motion.holding.contains(&n));
    debug_assert!(!motion.animating.contains(&n));
}

/// After a pass that may have changed what is held: asks the host for a wake at the earliest
/// time a held value is due, or tells it none is needed any more.
///
/// # Safety
///
/// The nodes that hold values are live (a destroyed node is forgotten); on this thread, with
/// no engine borrow held.
pub(crate) unsafe fn reschedule() {
    let call = crate::css::ENGINE.with(|e| {
        let mut e = e.borrow_mut();
        let motion = &mut e.motion;
        let animator = motion.animator?;
        let due = motion
            .holding
            .iter()
            // SAFETY: the caller's contract.
            .filter_map(|n| unsafe { node::at(*n) }.css.motion.as_ref())
            .flat_map(|m| {
                m.held
                    .iter()
                    .map(|(_, _, at)| *at)
                    .chain(m.display_hold.map(|(until, _)| until))
                    .chain(m.layout_wake)
                    .chain(m.metric_wake)
                    .chain(m.due.iter().map(|d| d.at))
            })
            .reduce(f64::min);
        // Frames while layout animates (the values due are delivered by those ticks too).
        let want = match due {
            _ if !motion.animating.is_empty() => Scheduled::Frames,
            Some(at) => Scheduled::Once(at),
            None => Scheduled::Off,
        };
        if want == motion.scheduled {
            return None;
        }
        motion.scheduled = want;
        let now = motion.now();
        Some(match want {
            Scheduled::Frames => (animator.schedule, tick::EVERY_FRAME, 0.0),
            Scheduled::Once(at) => (animator.schedule, tick::ONCE, (at - now).max(0.0)),
            Scheduled::Off => (animator.schedule, tick::OFF, 0.0),
        })
    });
    if let Some((schedule, mode, delay)) = call {
        // SAFETY: the animator registered this function to be called on this thread.
        unsafe { schedule(mode, delay) };
    }
}

/// Steps one node's layout and text metrics for the tick at `now`.
///
/// # Safety
///
/// `n` is live, on this thread, with no engine borrow held.
unsafe fn step_node(n: *mut Node, now: f64, relayout: &mut bool) {
    // SAFETY: the caller's contract.
    let node = unsafe { node::at(n) };
    let scale = node.scale;
    let style = crate::css::ENGINE.with(|e| {
        let mut e = e.borrow_mut();
        let e = &mut *e;
        crate::motion_layout::step(&mut e.motion, &mut e.calcs, &mut node.css, n, now, scale)
    });
    // Its text metrics in flight: its cascade takes them, so it is styled again.
    let metrics = crate::css::ENGINE.with(|e| {
        crate::motion_metrics::step(&mut e.borrow_mut().motion, &mut node.css, n, now)
    });
    if metrics {
        *relayout = true;
        // SAFETY: as above.
        unsafe { crate::css::mark(n, false) };
    }
    if let Some((style, restyle)) = style {
        node.css.computed = Some(style);
        *relayout = true;
        // SAFETY: as above.
        unsafe {
            // A key frame's keyword came or went: the node's cascade runs again.
            if restyle {
                crate::css::mark(n, false);
            }
            node::mark_dirty(n);
            node::refresh(n);
            for c in node::at(n).layout_children().to_vec() {
                node::refresh(c);
            }
        }
    }
}

/// The host's display link or timer fired: `now` is the frame's time on the animator's clock.
/// The values due by then go to the painter.
///
/// # Safety
///
/// On the UI thread, outside a layout.
pub(crate) unsafe fn tick(now: f64) {
    crate::ffi::drain_destroys();
    let holding_len = crate::css::ENGINE.with(|e| {
        let mut e = e.borrow_mut();
        let motion = &mut e.motion;
        motion.tick = Some(now);
        // A one-shot wake has fired: the next one is asked for again.
        if matches!(motion.scheduled, Scheduled::Once(_)) {
            motion.scheduled = Scheduled::Off;
        }
        motion.holding.len()
    });
    let mut relayout = false;
    let mut events: Vec<(*mut Node, Due)> = Vec::new();
    let mut woken: Vec<*mut Node> = Vec::new();
    // Walk backwards over the captured length: removing the current element with `swap_remove`
    // only moves an already-visited element from the tail into `idx`, and new pushes append past
    // `holding_len`.
    for idx in (0..holding_len).rev() {
        let Some(n) = crate::css::ENGINE.with(|e| e.borrow().motion.holding.get(idx).copied())
        else {
            continue;
        };
        let (ready, remove_at) = {
            // SAFETY: a node that holds values is live (a destroyed node is forgotten).
            let node = unsafe { node::at(n) };
            let Some(state) = node.css.motion.as_mut() else {
                continue;
            };
            let ready = if state.held.iter().any(|(_, _, at)| *at <= now) {
                let (ready, later): (Vec<_>, Vec<_>) = std::mem::take(&mut state.held)
                    .into_iter()
                    .partition(|(_, _, at)| *at <= now);
                state.held = later;
                ready
            } else {
                Vec::new()
            };
            state.transitions.prune(now);
            // A leaving box whose `display` transition is over: its style applies now.
            if state.display_hold.is_some_and(|(until, _)| until <= now) {
                relayout = true;
                // SAFETY: as above.
                unsafe { crate::css::mark(n, false) };
            }
            // Its motion events whose time has come, in the order of their times.
            if state.due.iter().any(|d| d.at <= now) {
                let (mut fire, later): (Vec<Due>, Vec<Due>) = std::mem::take(&mut state.due)
                    .into_iter()
                    .partition(|d| d.at <= now);
                state.due = later;
                // Stable: events of one moment in the order they were decided (a cancel before
                // the run of what replaced it).
                fire.sort_by(|a, b| a.at.total_cmp(&b.at));
                let iterated = fire.iter().any(|d| d.kind == event::ANIMATION_ITERATION);
                let mask = state.events;
                events.extend(
                    fire.into_iter()
                        .filter(|d| d.kind & mask != 0)
                        .map(|d| (n, d)),
                );
                if iterated {
                    state.arm_animations(now);
                }
            }
            // A keyframe animation or delayed transition of its layout or text metrics leaves
            // its delay: if it is not already on `motion.animating`, step it below.
            let due = |at: &mut Option<f64>| {
                let is = at.is_some_and(|at| at <= now);
                if is {
                    *at = None;
                }
                is
            };
            if (due(&mut state.layout_wake) | due(&mut state.metric_wake))
                && state.layout_listed.is_none()
            {
                woken.push(n);
            }
            let remove_at = (!state.holds()).then(|| state.listed.take()).flatten();
            settle(&mut node.css);
            (ready, remove_at)
        };
        if let Some(at) = remove_at {
            crate::css::ENGINE.with(|e| {
                // SAFETY: `n` is live at `at` and no longer borrowed above.
                unsafe { remove_holding_at(&mut e.borrow_mut().motion, n, at) };
            });
        }
        if ready.is_empty() {
            continue;
        }
        {
            // SAFETY: as above.
            let node = unsafe { node::at(n) };
            let text = node.measure.is_some();
            for (prop, value, _) in ready {
                if text && css_paint::affects_text_size(prop) {
                    relayout = true;
                    // SAFETY: as above.
                    unsafe { node::mark_dirty(n) };
                }
                node.css.paint_pending.retain(|(p, _)| *p != prop);
                node.css.paint_pending.push((prop, value));
            }
        }
        // SAFETY: the caller's contract.
        unsafe { crate::css::deliver(n) };
    }
    // The layout properties in motion: each node's style at this frame, walked backwards without
    // cloning the list.
    let animating_len = crate::css::ENGINE.with(|e| e.borrow().motion.animating.len());
    for idx in (0..animating_len).rev() {
        let Some(n) = crate::css::ENGINE.with(|e| e.borrow().motion.animating.get(idx).copied())
        else {
            continue;
        };
        // SAFETY: an animating node is live (a destroyed node is forgotten).
        unsafe { step_node(n, now, &mut relayout) };
    }
    for n in woken {
        // SAFETY: a woken node came from `holding` and is live.
        unsafe { step_node(n, now, &mut relayout) };
    }
    // SAFETY: the caller's contract.
    unsafe {
        if relayout {
            crate::css::relayout();
        }
        reschedule();
    }
    let hook = crate::css::ENGINE.with(|e| {
        let mut e = e.borrow_mut();
        e.motion.tick = None;
        e.motion
            .listener
            .or(e.motion.animator.and_then(|a| a.event))
    });
    // Last, with no engine state borrowed: a listener may change styles.
    if let Some(hook) = hook {
        for (n, d) in events {
            // SAFETY: the host registered this function for exactly these calls.
            unsafe { hook(n, d.kind, d.name.as_ptr().cast(), d.name.len(), d.elapsed) };
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Keyframe animations.

/// The `@keyframes` rules of a node's animations, resolved for its cascade: computed once per
/// cascade result and shared by the nodes that share it.
#[derive(Debug)]
pub(crate) struct Keyframes {
    kind: css_paint::NodeKind,
    parent: css_paint::Inherited,
    /// One per item of the node's animation list (`Declared::animations`); `None`: no
    /// `@keyframes` rule of that name applies.
    sets: Vec<Option<KeyframeSet>>,
}

#[derive(Debug)]
struct KeyframeSet {
    /// Only populated when `needs_box` is true, to recompute box-dependent frames on resize.
    frames: Vec<FrameInput>,
    /// A frame declares a value that needs the node's box (a percentage of it, a radius).
    needs_box: bool,
    /// The frames computed without the box: everything when `!needs_box`, and the cached frames
    /// for non-box frames when `needs_box`.
    resolved: Vec<ResolvedFrame>,
    /// Pre-built host tracks when `!needs_box`, shared across all nodes using this cascade.
    host_tracks: Vec<css_motion::Track>,
    /// The animation's default segment curve (`segment_curve(&item.easing)`), cached once.
    curve: css_motion::Curve,
    /// The layout properties its frames declare, each with its key frames: the engine steps
    /// them itself (`motion_layout`), no host gets them. A frame's value is one that
    /// interpolates (a length, a percentage, a `calc()`, a number), or `Int(i)` for one that
    /// doesn't: `layout_decls[i]`, its declarations.
    layout: Vec<css_motion::Track>,
    layout_decls: Vec<Vec<Decl>>,
    /// The text metrics its frames declare (`font-size`, `line-height`, `letter-spacing`), each
    /// with its key frames as computed for the node: the engine steps them too
    /// (`motion_metrics`).
    metrics: Vec<css_motion::Track>,
}

/// One key frame of a rule, for one of its offsets.
#[derive(Debug)]
struct FrameInput {
    offset: f32,
    /// Its `animation-timing-function`.
    easing: Option<Easing>,
    /// Whether this frame declares a box-dependent visual property (`follows_frame`).
    needs_box: bool,
    /// The node's declarations with the frame's over them (populated only when `needs_box`).
    decls: Vec<Decl>,
    /// The visual styles the frame declares.
    props: Vec<StyleProp>,
    /// What its lengths resolve against: the node's lens, with the frame's own font size when
    /// it declares one (`em` in a frame is of that frame's `font-size`).
    lens: Lens,
}

impl Keyframes {
    /// Resolves the `@keyframes` of `declared`'s animations for a node: `node_decls` are its
    /// final declarations, `vars` its custom properties, `bits` the media conditions that
    /// hold. Of several rules of one name, the last of the highest layer wins (unlayered
    /// above every layer), among those whose media condition holds.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn resolve(
        sheet: &css_schema::StyleSheet,
        bits: &[bool],
        declared: &Declared,
        node_decls: &[Decl],
        vars: &Vars,
        dark: bool,
        kind: css_paint::NodeKind,
        parent: &css_paint::Inherited,
        lens: Lens,
        parent_em: f32,
        base: Option<&taffy::Style>,
        calcs: &mut css_values::Calcs,
        keywords: bool,
        rtl: bool,
    ) -> Keyframes {
        let holds = |m: u16| bits.get(usize::from(m)).copied().unwrap_or(false);
        // The node's declarations as its layout style is made of them.
        let plain: Vec<Decl> = node_decls
            .iter()
            .filter(|d| !matches!(d, Decl::Wide(..)))
            .cloned()
            .collect();
        let mut decls_buf: Vec<Decl> = Vec::new();
        let mut plain_buf: Vec<Decl> = Vec::new();
        let sets = declared
            .animations
            .iter()
            .map(|item| {
                let rule = sheet
                    .keyframes
                    .iter()
                    .enumerate()
                    .filter(|(_, k)| k.name == item.name && k.media.is_none_or(holds))
                    .max_by_key(|(i, k)| (k.layer.map_or(u32::MAX, u32::from), *i))?
                    .1;
                let mut frames = Vec::new();
                let mut resolved: Vec<ResolvedFrame> = Vec::new();
                let mut metric_frames: Vec<ResolvedFrame> = Vec::new();
                let mut layout_frames: Vec<ResolvedFrame> = Vec::new();
                let mut layout_decls: Vec<Vec<Decl>> = Vec::new();
                for block in &rule.frames {
                    let own: Vec<Decl> = block
                        .decls
                        .iter()
                        .chain(
                            block
                                .conditional
                                .iter()
                                .filter(|(m, _)| holds(*m))
                                .flat_map(|(_, d)| d.iter()),
                        )
                        .filter_map(|d| d.known().cloned())
                        .map(|d| d.resolve_logical(rtl))
                        .collect();
                    let own = css_vars::resolve_with_dir(&own, vars, dark, rtl)
                        .decls
                        .into_owned();
                    let easing = own.iter().rev().find_map(|d| match d {
                        Decl::AnimationTimingFunction(list) => list.first().cloned(),
                        _ => None,
                    });
                    // The visual styles it declares, and the text metrics (which the engine
                    // steps itself, whatever the schema files them under).
                    let mut props: Vec<StyleProp> = Vec::new();
                    for d in &own {
                        let p = d.prop();
                        if (p.is_visual() || css_motion::interp::is_metric(p))
                            && !matches!(d, Decl::Wide(..))
                            && !props.contains(&p)
                        {
                            props.push(p);
                        }
                    }
                    decls_buf.clear();
                    decls_buf.extend_from_slice(node_decls);
                    decls_buf.extend(own.iter().filter(|d| props.contains(&d.prop())).cloned());
                    let frame_needs_box = decls_buf[node_decls.len()..]
                        .iter()
                        .any(|d| d.prop().follows_frame());
                    // Its font size, when it declares one: of the parent's, as the node's own.
                    let lens = if props.contains(&StyleProp::FontSize) {
                        plain_buf.clear();
                        plain_buf.extend(
                            decls_buf
                                .iter()
                                .filter(|d| !matches!(d, Decl::Wide(..)))
                                .cloned(),
                        );
                        let em = css_values::font_size(
                            &plain_buf,
                            &lens.with_em(parent_em),
                            &|_| None,
                        )
                        .unwrap_or(lens.em);
                        lens.with_em(em)
                    } else {
                        lens
                    };
                    let env = css_paint::PaintEnv { lens };
                    let (list, computed) = css_paint::compute(kind, &decls_buf, parent, &env);
                    let metric_values: PaintList = props
                        .iter()
                        .filter(|p| css_motion::interp::is_metric(**p))
                        .map(|p| (*p, computed.text_metric(*p)))
                        .collect();
                    let visual_values: PaintList = list
                        .into_iter()
                        .filter(|(p, _)| props.contains(p) && !css_motion::interp::is_metric(*p))
                        .collect();
                    for &offset in &block.offsets {
                        if !metric_values.is_empty() {
                            metric_frames.push(ResolvedFrame {
                                offset,
                                easing: easing.clone(),
                                values: metric_values.clone(),
                            });
                        }
                        resolved.push(ResolvedFrame {
                            offset,
                            easing: easing.clone(),
                            values: visual_values.clone(),
                        });
                        frames.push(FrameInput {
                            offset,
                            easing: easing.clone(),
                            needs_box: frame_needs_box,
                            decls: if frame_needs_box {
                                decls_buf.clone()
                            } else {
                                Vec::new()
                            },
                            props: if frame_needs_box {
                                props.clone()
                            } else {
                                Vec::new()
                            },
                            lens,
                        });
                    }
                    // Its layout properties: each one's value as the node's layout style
                    // would have it with the frame's declarations over the node's own.
                    let layout_own: Vec<&Decl> = own
                        .iter()
                        .filter(|d| {
                            let p = d.prop();
                            p.kind() == StyleKind::Layout
                                && p != StyleProp::Display
                                && !css_motion::interp::is_metric(p)
                        })
                        .collect();
                    if layout_own.is_empty() {
                        continue;
                    }
                    let style = base.map(|base| {
                        plain_buf.clear();
                        plain_buf.extend_from_slice(&plain);
                        plain_buf.extend(
                            layout_own
                                .iter()
                                .filter(|d| !matches!(d, Decl::Wide(..)))
                                .map(|d| (*d).clone()),
                        );
                        css_values::layout_style(base.clone(), &plain_buf, &lens, calcs)
                    });
                    let mut values: PaintList = Vec::new();
                    for d in &layout_own {
                        let p = d.prop();
                        if values.iter().any(|(q, _)| *q == p) {
                            continue;
                        }
                        let of_it = || layout_own.iter().filter(|d| d.prop() == p);
                        let wide = of_it().any(|d| matches!(d, Decl::Wide(..)));
                        let value = match &style {
                            Some(s) if css_motion::interp::is_layout(p) && !wide => {
                                Some(crate::motion_layout::get(s, p, calcs, keywords))
                                    .filter(|v| *v != StyleValue::Null)
                            }
                            _ => None,
                        };
                        // What doesn't interpolate goes to the cascade as it was declared.
                        let value = value.unwrap_or_else(|| {
                            layout_decls.push(of_it().map(|d| (*d).clone()).collect());
                            StyleValue::Int(layout_decls.len() as i32 - 1)
                        });
                        values.push((p, value));
                    }
                    for &offset in &block.offsets {
                        layout_frames.push(ResolvedFrame {
                            offset,
                            easing: easing.clone(),
                            values: values.clone(),
                        });
                    }
                }
                // The frames' styles were made to read values out of: their `calc()`s go.
                let made = calcs.take_pending();
                calcs.release(made);
                let layout = css_motion::animations::tracks(&layout_frames, &item.easing);
                let metrics = css_motion::animations::tracks(&metric_frames, &item.easing);
                let needs_box = frames.iter().any(|f| f.needs_box);
                let host_tracks = if needs_box {
                    Vec::new()
                } else {
                    frames.clear();
                    css_motion::animations::tracks(&resolved, &item.easing)
                };
                let curve = css_motion::segment_curve(&item.easing);
                Some(KeyframeSet {
                    frames,
                    needs_box,
                    resolved,
                    host_tracks,
                    curve,
                    layout,
                    layout_decls,
                    metrics,
                })
            })
            .collect();
        Keyframes {
            kind,
            parent: parent.clone(),
            sets,
        }
    }

    fn needs_box(&self) -> bool {
        self.sets.iter().flatten().any(|s| s.needs_box)
    }

    /// Pre-built host tracks and cached default curve of set `i` when none of its frames need
    /// the box.
    fn host_tracks(&self, i: usize) -> Option<(&[css_motion::Track], &css_motion::Curve)> {
        let set = self.sets.get(i)?.as_ref()?;
        (!set.needs_box).then_some((&set.host_tracks[..], &set.curve))
    }

    /// Cached default curve of set `i`.
    fn curve(&self, i: usize) -> Option<&css_motion::Curve> {
        Some(&self.sets.get(i)?.as_ref()?.curve)
    }

    /// Whether a key frame of one of the animations declares a text metric.
    pub(crate) fn has_metrics(&self) -> bool {
        self.sets.iter().flatten().any(|s| !s.metrics.is_empty())
    }

    /// The text metric tracks of the animation at `i` of the node's list; `None` when it has
    /// none.
    pub(crate) fn metrics(&self, i: usize) -> Option<&[css_motion::Track]> {
        let set = self.sets.get(i)?.as_ref()?;
        (!set.metrics.is_empty()).then_some(&set.metrics[..])
    }

    /// Whether a key frame of one of the animations declares a layout property.
    pub(crate) fn has_layout(&self) -> bool {
        self.sets.iter().flatten().any(|s| !s.layout.is_empty())
    }

    /// The layout tracks of the animation at `i` of the node's list, with the declarations
    /// their `Int` values stand for; `None` when it has none.
    pub(crate) fn layout(&self, i: usize) -> Option<(&[css_motion::Track], &[Vec<Decl>])> {
        let set = self.sets.get(i)?.as_ref()?;
        (!set.layout.is_empty()).then_some((&set.layout[..], &set.layout_decls[..]))
    }

    /// The frames of set `i`: borrowed when cached, computing only the frames that need the
    /// node's box on resize.
    fn frames<'a>(
        &'a self,
        i: usize,
        paint: Option<&css_paint::Paint<'_>>,
    ) -> Option<Cow<'a, [ResolvedFrame]>> {
        let set = self.sets.get(i)?.as_ref()?;
        match paint {
            Some(paint) if set.needs_box => Some(Cow::Owned(
                set.frames
                    .iter()
                    .zip(&set.resolved)
                    .map(|(f, cached)| {
                        if !f.needs_box {
                            return cached.clone();
                        }
                        let env = css_paint::PaintEnv { lens: f.lens };
                        let (list, _) = css_paint::compute_in_box(
                            self.kind,
                            &f.decls,
                            &self.parent,
                            &env,
                            paint,
                        );
                        f.resolved(list)
                    })
                    .collect(),
            )),
            _ => Some(Cow::Borrowed(&set.resolved)),
        }
    }
}

impl FrameInput {
    /// The frame with the values of the styles it declares, out of the node's computed list.
    fn resolved(&self, list: PaintList) -> ResolvedFrame {
        ResolvedFrame {
            offset: self.offset,
            easing: self.easing.clone(),
            // A text metric is the engine's own: no host gets a track of it.
            values: list
                .into_iter()
                .filter(|(p, _)| self.props.contains(p) && !css_motion::interp::is_metric(*p))
                .collect(),
        }
    }
}

/// In a style change of a node with motion state: its animation list is what its declarations
/// say now (CSS Animations 1 §3.2: names that are new start, names that left stop), with
/// `keyframes` resolved for its style. Queues the record for the host, or — when a key frame
/// needs the node's box — leaves it to the frame delivery (`animations_due`). Whether the node
/// needs that delivery.
pub(crate) fn animations_changed(
    motion: &mut Motion,
    css: &mut node::CssNode,
    n: *mut Node,
    keyframes: Option<&Rc<Keyframes>>,
) -> bool {
    let Some(state) = css.motion.as_mut() else {
        return false;
    };
    let declares = state
        .declared
        .as_ref()
        .is_some_and(|d| !d.animations.is_empty());
    if !declares && state.animations.is_empty() && state.sent.is_empty() {
        return false;
    }
    let now = motion.now();
    // A node that isn't rendered runs none (CSS Animations 1 §3: `display: none` ends them, and
    // showing the element starts them again).
    let list = match &state.declared {
        Some(d) if !state.hidden => &d.animations[..],
        _ => &[][..],
    };
    let changes = state
        .animations
        .update(list, now, &mut motion.next_animation);
    if state.events & event::ANIMATIONS != 0 {
        // One that left the list before its end was cancelled.
        for (run, elapsed) in &changes.stopped {
            // It had something still to come: it didn't reach its end.
            let pending_end = state
                .due
                .iter()
                .any(|d| d.animation == run.id && d.at > now && d.kind != event::ANIMATION_START);
            state.due.retain(|d| d.animation != run.id || d.at <= now);
            if pending_end {
                state.due.push(Due {
                    at: now,
                    kind: event::ANIMATION_CANCEL,
                    style: None,
                    animation: run.id,
                    name: run.name.clone(),
                    elapsed: elapsed.max(0.0),
                });
            }
        }
        if changes.any() {
            state.arm_animations(now);
        }
    }
    if changes.any() {
        state.sent_declared = None;
        state.sent_keyframes = None;
        state.sent_geom = None;
    }
    state.keyframes = if declares { keyframes.cloned() } else { None };
    let same_declared =
        matches!((&state.sent_declared, &state.declared), (Some(a), Some(b)) if Rc::ptr_eq(a, b));
    let same_keyframes = match (&state.sent_keyframes, &state.keyframes) {
        (Some(a), Some(b)) => Rc::ptr_eq(a, b),
        (None, None) => true,
        _ => false,
    };
    let has_compose = match &state.declared {
        Some(d) if !state.hidden => d
            .animations
            .iter()
            .any(|i| i.composition != css_schema::motion::Composition::Replace),
        _ => false,
    };
    let needs_box = state.keyframes.as_ref().is_some_and(|k| k.needs_box());
    if !changes.any()
        && same_declared
        && same_keyframes
        && !state.animations_due
        && !has_compose
        && (!needs_box || state.sent_geom.is_some())
    {
        track_holding(motion, css, n);
        return false;
    }
    if needs_box {
        state.animations_due = true;
        track_holding(motion, css, n);
        return true;
    }
    build_animations(motion, css, None);
    track_holding(motion, css, n);
    false
}

/// Builds the node's animations record from its running animations and its key frames (with
/// `paint`, its box, for the frames that need it) and queues it when it differs from what the
/// host was last sent.
pub(crate) fn build_animations(
    motion: &mut Motion,
    css: &mut node::CssNode,
    paint: Option<&css_paint::Paint<'_>>,
) {
    let Some(state) = css.motion.as_mut() else {
        return;
    };
    let list = match &state.declared {
        Some(d) if !state.hidden => &d.animations[..],
        _ => &[][..],
    };
    let needs_box = state.keyframes.as_ref().is_some_and(|k| k.needs_box());
    let same_declared = match (&state.sent_declared, &state.declared) {
        (Some(a), Some(b)) => Rc::ptr_eq(a, b),
        _ => false,
    };
    let same_keyframes = match (&state.sent_keyframes, &state.keyframes) {
        (Some(a), Some(b)) => Rc::ptr_eq(a, b),
        (None, None) => true,
        _ => false,
    };
    let same_geom = if needs_box {
        paint.is_some_and(|p| state.sent_geom == Some(p.geom))
    } else {
        true
    };
    let has_compose = match &state.declared {
        Some(d) if !state.hidden => d
            .animations
            .iter()
            .any(|i| i.composition != css_schema::motion::Composition::Replace),
        _ => false,
    };
    if !state.animations_due && same_declared && same_keyframes && same_geom && !has_compose {
        return;
    }
    state.animations_due = false;
    // Fast check by reference when no frame needs the box and no animation composes over
    // `css.paint`: if every active animation matches `state.sent` in place, skip allocating
    // `out` and cloning tracks altogether (even across passes where the cascade cache cleared).
    if !needs_box && !has_compose {
        let mut sent_idx = 0usize;
        let mut matches = true;
        for (i, (item, run)) in list.iter().zip(&state.animations.running).enumerate() {
            let Some((cached, curve)) = state.keyframes.as_ref().and_then(|k| k.host_tracks(i))
            else {
                continue;
            };
            if cached.is_empty() {
                continue;
            }
            let Some(prev) = state.sent.get(sent_idx) else {
                matches = false;
                break;
            };
            if prev.id != run.id
                || prev.name != item.name
                || prev.duration != item.duration
                || prev.delay != item.delay
                || prev.iterations != item.iterations
                || prev.direction != item.direction
                || prev.fill != item.fill
                || prev.paused != item.paused
                || prev.curve != *curve
                || prev.tracks.as_slice() != cached
            {
                matches = false;
                break;
            }
            sent_idx += 1;
        }
        if matches && sent_idx == state.sent.len() {
            if list.is_empty() {
                state.sent_declared = None;
                state.sent_keyframes = None;
                state.sent_geom = None;
            } else {
                state.sent_declared = state.declared.clone();
                state.sent_keyframes = state.keyframes.clone();
                state.sent_geom = None;
            }
            settle(css);
            return;
        }
    }
    let now = motion.now();
    let mut out: Vec<css_motion::Animation> = Vec::new();
    let mut elapsed: Vec<f32> = Vec::new();
    for (i, (item, run)) in list.iter().zip(&state.animations.running).enumerate() {
        let (mut tracks, curve) =
            if let Some((cached, curve)) = state.keyframes.as_ref().and_then(|k| k.host_tracks(i)) {
                if cached.is_empty() {
                    continue;
                }
                (cached.to_vec(), curve.clone())
            } else {
                let Some(frames) = state.keyframes.as_ref().and_then(|k| k.frames(i, paint)) else {
                    continue;
                };
                let t = css_motion::animations::tracks(&frames, &item.easing);
                if t.is_empty() {
                    continue;
                }
                let curve = state
                    .keyframes
                    .as_ref()
                    .and_then(|k| k.curve(i))
                    .cloned()
                    .unwrap_or_else(|| css_motion::segment_curve(&item.easing));
                (t, curve)
            };
        // `animation-composition`: a key frame's value over the node's own, folded in here so
        // that a host plays `add` and `accumulate` as it plays `replace`.
        if item.composition != css_schema::motion::Composition::Replace {
            for track in &mut tracks {
                let base = css
                    .paint
                    .iter()
                    .find(|(p, _)| *p == track.style)
                    .map_or(&StyleValue::Null, |(_, v)| v);
                for frame in &mut track.frames {
                    if let Some(v) = &frame.value {
                        frame.value = Some(css_motion::compose::compose(
                            track.style,
                            base,
                            v,
                            item.composition,
                        ));
                    }
                }
            }
        }
        elapsed.push((run.elapsed(now) * 1000.0) as f32);
        out.push(css_motion::Animation {
            id: run.id,
            name: item.name.clone(),
            duration: item.duration,
            delay: item.delay,
            iterations: item.iterations,
            direction: item.direction,
            fill: item.fill,
            paused: item.paused,
            elapsed: 0.0,
            curve,
            tracks,
        });
    }
    if out != state.sent {
        state.sent = out.clone();
        for (a, e) in out.iter_mut().zip(elapsed) {
            a.elapsed = e;
        }
        // One list per batch: a later one replaces an earlier one not yet delivered.
        state
            .records
            .retain(|r| !matches!(r, Record::Animations(_)));
        state.records.push(Record::Animations(out));
    }
    if list.is_empty() {
        state.sent_declared = None;
        state.sent_keyframes = None;
        state.sent_geom = None;
    } else {
        state.sent_declared = state.declared.clone();
        state.sent_keyframes = state.keyframes.clone();
        state.sent_geom = if needs_box {
            paint.map(|p| p.geom)
        } else {
            None
        };
    }
    settle(css);
}

/// Whether the node's animations must be built at its frame delivery: after a style change
/// that waits for the box, or — `resized` — because a key frame follows the box.
pub(crate) fn animations_at_delivery(css: &node::CssNode, resized: bool) -> bool {
    css.motion.as_ref().is_some_and(|m| {
        m.animations_due || (resized && m.keyframes.as_ref().is_some_and(|k| k.needs_box()))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use css_schema::{Style, TransitionTarget};

    #[test]
    fn decision_kept_preserves_held_discrete_value() {
        let prop = StyleProp::MixBlendMode;
        let k0 = StyleValue::Keyword(0);
        let k1 = StyleValue::Keyword(1);
        let declared = Rc::new(
            Declared::of(&[
                Style::TransitionProperty(vec![TransitionTarget::Prop(prop)]),
                Style::TransitionDuration(vec![1000.0]),
                Style::TransitionTimingFunction(vec![Easing::Linear]),
                Style::TransitionBehavior(vec![true]),
            ])
            .unwrap(),
        );
        let mut motion = Motion::default();
        let mut node = Box::new(Node::new(1.0));
        let n: *mut Node = &mut *node;

        // First change 0 -> 1 at t = 10.0: held until 10.5.
        motion.tick = Some(10.0);
        let out = style_changed(
            &mut motion,
            &mut node.css,
            n,
            Some(&declared),
            &[(prop, k0.clone())],
            vec![(prop, k1.clone())],
            true,
        );
        assert!(out.is_empty());
        assert_eq!(node.css.motion.as_ref().unwrap().held.len(), 1);

        // Same target 0 -> 1 reported again at t = 10.2 (`Decision::Kept`): held value must stay.
        motion.tick = Some(10.2);
        let out = style_changed(
            &mut motion,
            &mut node.css,
            n,
            Some(&declared),
            &[(prop, k0.clone())],
            vec![(prop, k1.clone())],
            true,
        );
        assert!(out.is_empty());
        let held = &node.css.motion.as_ref().unwrap().held;
        assert_eq!(held.len(), 1, "Decision::Kept must preserve held value");
        assert_eq!(held[0].0, prop);
        assert_eq!(held[0].1, k1);

        // Taking it back 1 -> 0 before the flip (`Decision::Nothing`) still clears `held`.
        motion.tick = Some(10.3);
        let out = style_changed(
            &mut motion,
            &mut node.css,
            n,
            Some(&declared),
            &[(prop, k1)],
            vec![(prop, k0)],
            true,
        );
        assert!(out.is_empty());
        assert!(
            node.css.motion.as_ref().is_none_or(|m| m.held.is_empty()),
            "Decision::Nothing must drop held value"
        );
        // Clean up `motion.holding` before dropping `node`.
        unsafe { forget(&mut motion, &mut css_values::Calcs::default(), n) };
    }
}
