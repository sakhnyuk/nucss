//! Motion engine for `crates/nucss-rn`: CSS Transitions, `@keyframes` Animations,
//! `@starting-style`, `display: none` hold, `-nuc-spring()` velocity inheritance,
//! 8 CSS motion events, and view-recycling reset.
//!
//! Zero `thread_local!` state, zero Taffy, `#![deny(unsafe_code)]`.

use std::ffi::c_char;
use std::sync::Arc;

use css_match::{FxHashMap, Sheet};
use css_motion::animations::{self, Animations};
use css_motion::sample::{self, Phase};
use css_motion::wire::Curve;
use css_motion::{AnimationItem, Decision, Declared, Transitions};
use css_paint::Inherited;
use css_schema::motion::Composition;
use css_schema::{Easing, Style as Decl, StyleKind, StyleProp, StyleSheet};
use css_values::Lens;
use css_vars::Vars;

use crate::motion_interp::{
    RnAnimValue, TRACKED_PROPS, TransformChannels, apply_value, compose_rn, discrete_token,
    extract_value, interpolate, is_important, rn_interpolable, sync_transform_channels,
    to_css_motion_value, transform_spring_velocity_share,
};
use crate::node::{ComponentKind, NodeFlags, RnNode};
use crate::patch::*;
use crate::resolve::{ColorRoles, ResolvedMotionData, resolve_keyframe_decls};
use crate::tree::Tree;

const TIME_EPS: f64 = 1e-9;

/// Checks whether a stylesheet declares any motion feature (used to gate the fast path).
pub fn sheet_declares_motion(sheet: &StyleSheet) -> bool {
    !sheet.keyframes.is_empty()
        || sheet.rules.iter().any(|r| {
            r.starting
                || r.decls
                    .iter()
                    .filter_map(|d| d.known())
                    .any(|d| matches!(d.prop().kind(), StyleKind::Transition | StyleKind::Motion))
        })
}

/// Lossless endpoint storage for one running transition (enables exact mid-flight retargeting
/// for colors, shadows, filters, radii, and transforms in addition to scalars).
#[derive(Clone, Debug)]
struct RnTransitionExtra {
    from: RnAnimValue,
    to: RnAnimValue,
    last_sampled: Option<RnAnimValue>,
    discrete_flip_at: Option<f64>,
}

/// One resolved keyframe stop for a single CSS property.
#[derive(Clone, Debug)]
struct RnAnimFrame {
    offset: f32,
    curve: Curve,
    value: Option<RnAnimValue>,
}

/// One animated property track inside a resolved `@keyframes` rule.
#[derive(Clone, Debug)]
struct RnAnimTrack {
    prop: StyleProp,
    frames: Vec<RnAnimFrame>,
}

/// Resolved `@keyframes` tracks for one entry of `animation-name`.
#[derive(Clone, Debug)]
struct ResolvedRnAnim {
    tracks: Vec<RnAnimTrack>,
}

/// A queued motion event waiting for its timestamp (never emitted inside `commit()`).
#[derive(Clone, Debug)]
struct DueEvent {
    at: f64,
    kind: u8,
    style: Option<StyleProp>,
    animation: u32,
    name: String,
    elapsed: f64,
}

/// Context passed into motion resolution for `@keyframes` evaluation.
pub struct KeyframesCtx<'a> {
    pub sheet: Option<&'a Sheet>,
    pub media_bits: &'a [bool],
    pub vars: &'a Vars,
    pub parent_inherited: &'a Inherited,
    pub parent_em: f32,
    pub base_lens: &'a Lens,
    pub kind: ComponentKind,
    pub font_scale: f32,
    pub high_contrast: bool,
    pub color_roles: &'a ColorRoles,
}

/// Per-node motion state stored in side-table `MotionEngine::nodes` (+0 bytes on `RnNode`).
#[derive(Clone, Debug, Default)]
pub struct NodeMotion {
    pub declared: Option<Arc<Declared>>,
    pub events_mask: u8,
    pub target_channels: TransformChannels,
    transitions: Transitions,
    tr_extra: FxHashMap<StyleProp, RnTransitionExtra>,
    animations: Animations,
    /// `(run_id, delay_s, active_end_s)` for currently tracked animations (for accurate cancel events).
    anim_meta: Vec<(u32, f64, Option<f64>)>,
    anim_tracks: Vec<Option<ResolvedRnAnim>>,
    /// Held `display` value while transitioning to `display: none` with `allow-discrete`.
    /// `None` inner value means `DISPLAY` was absent in `present_layout_mask` (default flex).
    display_hold: Option<(f64, Option<u8>)>,
    pub(crate) hidden: bool,
    skip_next_transition: bool,
    reset_flush_pending: bool,
    skip_until: f64,
    due: Vec<DueEvent>,
    /// Current on-screen effective style when motion alters `RnNode::resolved`.
    pub effective: Option<ResolvedStyle>,
    /// Last on-screen emitted style preserved across `reset_node` so layout/visual resets
    /// always diff against what ShadowTree / platform view actually displayed.
    last_emitted: Option<ResolvedStyle>,
    /// True after `VISUAL_ONLY` frames have been emitted without a `ShadowTree::commit`.
    had_visual_only_frames: bool,
    /// Union of visual mask bits modified during `VISUAL_ONLY` frames since last sync.
    visual_dirty_mask: u64,
    /// True if currently listed in `MotionEngine::active_indices`.
    listed_active: bool,
}

impl NodeMotion {
    fn has_active_work(&self, now: f64) -> bool {
        if !self.transitions.is_empty() || self.display_hold.is_some() || !self.due.is_empty() {
            return true;
        }
        if self.had_visual_only_frames || self.last_emitted.is_some() {
            return true;
        }
        if !self.hidden
            && let Some(declared) = &self.declared
        {
            for (item, run) in declared.animations.iter().zip(&self.animations.running) {
                if run.paused_at.is_some() {
                    continue;
                }
                let elapsed = run.elapsed(now);
                let at = sample::at(item, elapsed);
                if at.phase != Phase::After {
                    return true;
                }
            }
        }
        false
    }

    fn can_gc(&self) -> bool {
        self.declared.is_none()
            && self.events_mask == 0
            && self.transitions.is_empty()
            && self.animations.is_empty()
            && self.display_hold.is_none()
            && self.due.is_empty()
            && self.effective.is_none()
            && self.last_emitted.is_none()
            && !self.skip_next_transition
            && !self.had_visual_only_frames
            && !self.hidden
    }

    fn transition_meta(&self, prop: StyleProp) -> Option<(f64, f64)> {
        self.transitions
            .running
            .iter()
            .find(|r| r.prop == prop)
            .map(|r| (r.created, r.delay))
    }

    fn note_transition(&mut self, prop: StyleProp, before: Option<(f64, f64)>, now: f64) {
        if (self.events_mask & NUC_RN_MOTION_EVENTS_TRANSITIONS) == 0 {
            return;
        }
        let Some(name) = prop.name() else {
            return;
        };
        let running = self.transitions.running.iter().find(|r| r.prop == prop);
        if let (Some((created, _)), Some(r)) = (before, running)
            && r.created == created
        {
            return;
        }
        self.due.retain(|d| d.style != Some(prop) || d.at <= now + TIME_EPS);
        let mut push = |kind: u8, at: f64, elapsed: f64| {
            if (self.events_mask & kind) != 0 {
                self.due.push(DueEvent {
                    at,
                    kind,
                    style: Some(prop),
                    animation: 0,
                    name: name.to_owned(),
                    elapsed,
                });
            }
        };
        if let Some((created, delay)) = before {
            push(
                NUC_RN_MOTION_EVENT_TRANSITION_CANCEL,
                now,
                (now - created - delay).max(0.0),
            );
        }
        if let Some(r) = running {
            let skipped = (-r.delay).max(0.0).min(r.duration);
            push(NUC_RN_MOTION_EVENT_TRANSITION_RUN, now, skipped);
            push(
                NUC_RN_MOTION_EVENT_TRANSITION_START,
                r.created + r.delay.max(0.0),
                skipped,
            );
            push(NUC_RN_MOTION_EVENT_TRANSITION_END, r.end(), r.duration);
        }
    }

    fn arm_animations(&mut self, now: f64) {
        self.due.retain(|d| d.animation == 0 || d.at <= now + TIME_EPS);
        if (self.events_mask & NUC_RN_MOTION_EVENTS_ANIMATIONS) == 0 || self.hidden {
            return;
        }
        let Some(declared) = self.declared.clone() else {
            return;
        };
        let mut next: Vec<DueEvent> = Vec::new();
        for (item, run) in declared.animations.iter().zip(&self.animations.running) {
            if run.paused_at.is_some() {
                continue;
            }
            let delay = f64::from(item.delay) / 1000.0;
            let duration = f64::from(item.duration) / 1000.0;
            let iterations = f64::from(item.iterations);
            let elapsed = run.elapsed(now);
            let mut push = |kind: u8, after: f64, at_elapsed: f64| {
                if (self.events_mask & kind) != 0 {
                    next.push(DueEvent {
                        at: now + after,
                        kind,
                        style: None,
                        animation: run.id,
                        name: item.name.clone(),
                        elapsed: at_elapsed,
                    });
                }
            };
            let begin = delay.max(0.0);
            if elapsed < begin - TIME_EPS
                || ((elapsed - begin).abs() <= TIME_EPS && run.started + begin >= now - TIME_EPS)
            {
                push(
                    NUC_RN_MOTION_EVENT_ANIMATION_START,
                    (begin - elapsed).max(0.0),
                    (-delay).max(0.0),
                );
            }
            let end = animations::active_end(item);
            if duration > 0.0 {
                let k = ((elapsed - delay) / duration).floor().max(0.0) + 1.0;
                if iterations < 0.0 || k < iterations - TIME_EPS {
                    let after = delay + k * duration - elapsed;
                    if after > -TIME_EPS {
                        push(
                            NUC_RN_MOTION_EVENT_ANIMATION_ITERATION,
                            after.max(0.0),
                            k * duration,
                        );
                    }
                }
            }
            if let Some(end) = end
                && end > elapsed - TIME_EPS
            {
                let total_active = if duration > 0.0 && iterations > 0.0 {
                    duration * iterations
                } else {
                    0.0
                };
                push(
                    NUC_RN_MOTION_EVENT_ANIMATION_END,
                    (end - elapsed).max(0.0),
                    total_active,
                );
            }
        }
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

    /// Computes next wake requirement for this node at `now` (seconds).
    /// Returns `(needs_every_frame, earliest_once_at)`.
    fn wake_requirement(&self, now: f64) -> (bool, Option<f64>) {
        if (self.had_visual_only_frames || self.last_emitted.is_some())
            && self.transitions.is_empty()
            && self.display_hold.is_none()
            && !self.has_running_active_animation(now)
        {
            // Needs an immediate tick to emit FINAL_SYNC (visual or layout reset).
            return (false, Some(now));
        }

        let mut every_frame = false;
        let mut earliest: Option<f64> = None;
        let mut note_once = |t: f64| {
            earliest = Some(match earliest {
                Some(cur) => cur.min(t),
                None => t,
            });
        };

        for r in &self.transitions.running {
            if now >= r.end() - TIME_EPS {
                note_once(now);
            } else if r.prop == StyleProp::Visibility {
                if now < r.starts_at() - TIME_EPS {
                    note_once(r.starts_at());
                } else {
                    if let Some(extra) = self.tr_extra.get(&r.prop)
                        && matches!(extra.from, RnAnimValue::Keyword(NUC_RN_VISIBILITY_HIDDEN))
                        && now <= r.starts_at() + TIME_EPS
                    {
                        // Wake immediately after active interval starts so `hidden -> visible`
                        // becomes `visible` on `(0, 1)`.
                        note_once(r.starts_at() + 1e-4);
                    }
                    note_once(r.end());
                }
            } else if r.discrete {
                if let Some(extra) = self.tr_extra.get(&r.prop)
                    && let Some(flip_at) = extra.discrete_flip_at
                    && flip_at > now + TIME_EPS
                {
                    note_once(flip_at);
                }
                note_once(r.end());
            } else if now < r.starts_at() - TIME_EPS {
                note_once(r.starts_at());
            } else {
                every_frame = true;
            }
        }

        if let Some((until, _)) = self.display_hold {
            note_once(until.max(now));
        }

        if !self.hidden
            && let Some(declared) = &self.declared
        {
            for (item, run) in declared.animations.iter().zip(&self.animations.running) {
                if run.paused_at.is_some() {
                    continue;
                }
                let elapsed = run.elapsed(now);
                let at = sample::at(item, elapsed);
                match at.phase {
                    Phase::Active => {
                        every_frame = true;
                    }
                    Phase::Before => {
                        if let Some(wait) = sample::until_phase_change(item, elapsed) {
                            note_once(now + wait);
                        }
                    }
                    Phase::After => {}
                }
            }
        }

        for d in &self.due {
            note_once(d.at.max(now));
        }

        (every_frame, earliest)
    }

    fn has_running_active_animation(&self, now: f64) -> bool {
        if self.hidden {
            return false;
        }
        let Some(declared) = &self.declared else {
            return false;
        };
        declared
            .animations
            .iter()
            .zip(&self.animations.running)
            .any(|(item, run)| {
                run.paused_at.is_none() && sample::at(item, run.elapsed(now)).phase != Phase::After
            })
    }

    /// Evaluates the effective style at `now` by layering `@keyframes` animations, active
    /// transitions (higher cascade origin per CSS Cascade 5 §6.1: `base -> keyframes -> transitions -> !important`),
    /// and `display_hold` onto `base_target`.
    /// Returns `Some(effective)` if it differs from `base_target`, or `None` if identical.
    fn evaluate_effective(
        &mut self,
        base_target: &ResolvedStyle,
        now: f64,
    ) -> Option<ResolvedStyle> {
        let mut any_override = false;
        let mut out = base_target.clone();
        let mut ch = self.target_channels.clone();
        let mut ch_dirty = false;

        // 1. `@keyframes` animations (in `animation-name` order; `!important` beats animations)
        if !self.hidden
            && let Some(declared) = self.declared.as_ref()
        {
            for ((item, run), tracks_opt) in declared
                .animations
                .iter()
                .zip(&self.animations.running)
                .zip(&self.anim_tracks)
            {
                let Some(resolved_anim) = tracks_opt.as_ref() else {
                    continue;
                };
                let elapsed = run.elapsed(now);
                let at = sample::at(item, elapsed);
                let Some(progress) = at.progress else {
                    continue;
                };
                for track in &resolved_anim.tracks {
                    if is_important(track.prop, base_target) {
                        continue;
                    }
                    let underlying = extract_value(track.prop, &out, Some(&ch));
                    let sampled = sample_rn_track(
                        track,
                        progress,
                        &underlying,
                        item.composition,
                    );
                    if apply_value(track.prop, &sampled, &mut out, Some(&mut ch)) {
                        ch_dirty = true;
                    }
                    any_override = true;
                }
            }
        }

        // 2. Active transitions (CSS Cascade 5 §6.1: transitions override animations)
        for r in &self.transitions.running {
            if now >= r.end() - TIME_EPS {
                continue;
            }
            let Some(extra) = self.tr_extra.get_mut(&r.prop) else {
                continue;
            };
            let val = if r.prop == StyleProp::Visibility {
                if now <= r.starts_at() + TIME_EPS {
                    extra.from.clone()
                } else {
                    let p = r.progress(now);
                    interpolate(r.prop, &extra.from, &extra.to, p)
                }
            } else if r.discrete {
                let flip_at = extra.discrete_flip_at.unwrap_or(r.end());
                if now < flip_at - TIME_EPS {
                    extra.from.clone()
                } else {
                    extra.to.clone()
                }
            } else if now <= r.starts_at() + TIME_EPS {
                extra.from.clone()
            } else {
                let p = r.progress(now);
                interpolate(r.prop, &extra.from, &extra.to, p)
            };
            extra.last_sampled = Some(val.clone());
            if apply_value(r.prop, &val, &mut out, Some(&mut ch)) {
                ch_dirty = true;
            }
            any_override = true;
        }

        if ch_dirty {
            sync_transform_channels(&ch, &mut out);
        }

        // 3. `display: none` hold (CSS Display 4 §2.3)
        if let Some((until, prev_display)) = self.display_hold
            && now < until - TIME_EPS
        {
            match prev_display {
                Some(d) => {
                    out.patch.display = d;
                    out.patch.present_layout_mask |= NUC_RN_LAYOUT_DISPLAY;
                }
                None => {
                    out.patch.present_layout_mask &= !NUC_RN_LAYOUT_DISPLAY;
                }
            }
            any_override = true;
        }

        if any_override {
            out.patch.flags |=
                NUC_RN_PATCH_FLAG_HAS_MOTION | NUC_RN_PATCH_FLAG_NEEDS_NON_COLLAPSABLE;
            Some(out)
        } else {
            None
        }
    }
}

/// Snapshot of one node's pre-commit motion + resolved state for speculative commit rollback.
#[derive(Clone, Debug)]
struct MotionNodeSnapshot {
    motion: Option<NodeMotion>,
    has_motion_flag: bool,
    resolved: Option<Box<ResolvedStyle>>,
}

/// Active or pending speculative commit transaction.
#[derive(Debug)]
struct MotionCommitTxn {
    surface_id: i32,
    entries: FxHashMap<(i32, i32), MotionNodeSnapshot>,
}

/// Window (in seconds) during which `resetMotion()` suppresses a transition on the next recycled commit.
/// If a recycled cell's updated props arrive later than this window without an intervening flush,
/// normal transitions resume so a stale reset never disables transitions indefinitely.
const RESET_SKIP_WINDOW_SECS: f64 = 0.5;

/// Engine-wide motion subsystem owned by `NucRnEngine` (zero global/thread-local state).
#[derive(Debug, Default)]
pub struct MotionEngine {
    pub sheet_has_motion: bool,
    pub now_s: f64,
    last_tick_now_s: Option<f64>,
    next_anim_id: u32,
    pub nodes: FxHashMap<u32, NodeMotion>,
    active_indices: Vec<u32>,
    tick_scratch: Vec<u32>,
    next_txn_id: u64,
    active_txn: Option<u64>,
    pending_txns: FxHashMap<u64, MotionCommitTxn>,
}

impl MotionEngine {
    pub fn new() -> Self {
        Self {
            sheet_has_motion: false,
            now_s: 0.0,
            last_tick_now_s: None,
            next_anim_id: 1,
            nodes: FxHashMap::default(),
            active_indices: Vec::new(),
            tick_scratch: Vec::new(),
            next_txn_id: 1,
            active_txn: None,
            pending_txns: FxHashMap::default(),
        }
    }

    /// Begins a speculative motion commit transaction on `surface_id`.
    /// Returns `0` (O(1), zero allocations) when no motion exists in the stylesheet or live nodes.
    pub fn begin_commit(&mut self, surface_id: i32) -> u64 {
        if !self.sheet_has_motion && self.nodes.is_empty() {
            return 0;
        }
        let id = self.next_txn_id;
        self.next_txn_id = self.next_txn_id.wrapping_add(1).max(1);
        self.pending_txns.insert(
            id,
            MotionCommitTxn {
                surface_id,
                entries: FxHashMap::default(),
            },
        );
        self.active_txn = Some(id);
        id
    }

    #[inline]
    pub fn has_active_txn_for(&self, surface_id: i32) -> bool {
        let Some(id) = self.active_txn else {
            return false;
        };
        self.pending_txns
            .get(&id)
            .is_some_and(|t| t.surface_id == surface_id || t.surface_id == NUC_RN_ALL_SURFACES)
    }

    /// Records the pre-commit snapshot of `(surface_id, tag)` into the active transaction (first-write wins).
    pub fn record_txn_snapshot(&mut self, surface_id: i32, tag: i32, idx: u32, node: &RnNode) {
        let Some(id) = self.active_txn else {
            return;
        };
        let Some(txn) = self.pending_txns.get_mut(&id) else {
            return;
        };
        if txn.surface_id != surface_id && txn.surface_id != NUC_RN_ALL_SURFACES {
            return;
        }
        txn.entries
            .entry((surface_id, tag))
            .or_insert_with(|| MotionNodeSnapshot {
                motion: self.nodes.get(&idx).cloned(),
                has_motion_flag: node.flags.has(NodeFlags::HAS_MOTION),
                resolved: node.resolved.clone(),
            });
    }

    pub fn commit_txn(&mut self, txn_id: u64) {
        if txn_id == 0 {
            return;
        }
        self.pending_txns.remove(&txn_id);
        if self.active_txn == Some(txn_id) {
            self.active_txn = None;
        }
    }

    pub fn rollback_txn(&mut self, tree: &mut Tree, txn_id: u64) {
        if txn_id == 0 {
            return;
        }
        if self.active_txn == Some(txn_id) {
            self.active_txn = None;
        }
        let Some(txn) = self.pending_txns.remove(&txn_id) else {
            return;
        };
        let last_tick_s = self.last_tick_now_s;
        for ((sid, tag), snap) in txn.entries {
            let Some(idx) = tree.get_idx(sid, tag) else {
                continue;
            };
            // Preserve side effects applied outside this commit (e.g. UI-thread ticks that already
            // pushed visual frames directly to platform views and drained due events up to `last_tick_s`).
            let (cur_had_visual, cur_visual_dirty, cur_last_emitted) =
                if let Some(cur) = self.nodes.get(&idx) {
                    (
                        cur.had_visual_only_frames,
                        cur.visual_dirty_mask,
                        cur.last_emitted.clone(),
                    )
                } else {
                    (false, 0u64, None)
                };
            {
                let node = tree.node_mut(idx);
                node.resolved = snap.resolved;
                node.flags.set_to(NodeFlags::HAS_MOTION, snap.has_motion_flag);
            }
            match snap.motion {
                Some(mut m) => {
                    if let Some(tick_s) = last_tick_s {
                        m.due.retain(|d| d.at > tick_s + TIME_EPS);
                    }
                    m.had_visual_only_frames |= cur_had_visual;
                    m.visual_dirty_mask |= cur_visual_dirty;
                    if m.last_emitted.is_none() {
                        m.last_emitted = cur_last_emitted;
                    }
                    m.listed_active = self.active_indices.contains(&idx);
                    self.nodes.insert(idx, m);
                    self.refresh_active_entry(idx);
                }
                None => {
                    if cur_had_visual || cur_visual_dirty != 0 {
                        let mut m = NodeMotion {
                            had_visual_only_frames: cur_had_visual,
                            visual_dirty_mask: cur_visual_dirty,
                            last_emitted: cur_last_emitted,
                            ..NodeMotion::default()
                        };
                        m.listed_active = self.active_indices.contains(&idx);
                        tree.node_mut(idx).flags.set(NodeFlags::HAS_MOTION);
                        self.nodes.insert(idx, m);
                        self.refresh_active_entry(idx);
                    } else {
                        self.nodes.remove(&idx);
                        self.remove_active(idx);
                    }
                }
            }
        }
    }

    pub fn set_now_ms(&mut self, now_ms: f64) {
        if now_ms.is_finite() {
            let s = now_ms / 1000.0;
            if s >= self.now_s {
                self.now_s = s;
            }
        }
    }

    #[cfg(feature = "full")]
    #[inline]
    pub(crate) fn now_s(&self) -> f64 {
        self.now_s
    }

    pub fn on_stylesheet_changed(&mut self, sheet: &StyleSheet) {
        self.sheet_has_motion = sheet_declares_motion(sheet);
    }

    pub fn get_effective(&self, idx: u32) -> Option<&ResolvedStyle> {
        self.nodes.get(&idx).and_then(|m| m.effective.as_ref())
    }

    pub fn on_remove_node(&mut self, idx: u32) {
        if self.nodes.remove(&idx).is_some() {
            self.remove_active(idx);
        }
    }

    pub fn on_remove_surface(&mut self, surface_id: i32, indices: &[u32]) {
        if !self.pending_txns.is_empty() {
            self.pending_txns.retain(|&id, txn| {
                if txn.surface_id == surface_id {
                    if self.active_txn == Some(id) {
                        self.active_txn = None;
                    }
                    false
                } else {
                    true
                }
            });
        }
        if self.nodes.is_empty() {
            return;
        }
        for &idx in indices {
            if self.nodes.remove(&idx).is_some() {
                self.remove_active(idx);
            }
        }
    }

    pub fn set_node_events(&mut self, tree: &mut Tree, idx: u32, event_mask: u32) {
        let mask = (event_mask & 0xFF) as u8;
        if !self.pending_txns.is_empty() {
            let key = {
                let n = tree.node(idx);
                (n.surface_id, n.tag)
            };
            for txn in self.pending_txns.values_mut() {
                if let Some(snap) = txn.entries.get_mut(&key) {
                    if mask == 0 {
                        if let Some(m) = snap.motion.as_mut() {
                            m.events_mask = 0;
                            m.due.clear();
                        }
                    } else {
                        let m = snap.motion.get_or_insert_with(NodeMotion::default);
                        m.events_mask = mask;
                        snap.has_motion_flag = true;
                    }
                }
            }
        }
        if mask == 0 {
            let should_gc = if let Some(state) = self.nodes.get_mut(&idx) {
                state.events_mask = 0;
                state.due.clear();
                state.can_gc()
            } else {
                return;
            };
            self.refresh_active_entry(idx);
            if should_gc {
                self.nodes.remove(&idx);
                self.remove_active(idx);
                tree.node_mut(idx).flags.clear(NodeFlags::HAS_MOTION);
            }
            return;
        }
        let state = self.nodes.entry(idx).or_default();
        state.events_mask = mask;
        tree.node_mut(idx).flags.set(NodeFlags::HAS_MOTION);
        // Arm animations already running on this node if events were attached later.
        let now = self.now_s;
        state.arm_animations(now);
        self.refresh_active_entry(idx);
    }

    /// Cancels active motion on `idx` (and optionally its subtree) and marks `skip_next_transition`
    /// so recycled views snap cleanly without animating from stale state.
    /// Returns the number of affected nodes.
    pub fn reset_node(
        &mut self,
        tree: &mut Tree,
        root_idx: u32,
        subtree: bool,
        emit_cancel: bool,
    ) -> i32 {
        let mut stack = vec![root_idx];
        let mut count = 0i32;
        let now = self.now_s;

        while let Some(idx) = stack.pop() {
            if !tree.node(idx).flags.has(NodeFlags::ALIVE) {
                continue;
            }
            if subtree && !tree.node(idx).children.is_empty() {
                stack.extend_from_slice(&tree.node(idx).children);
            }
            count += 1;

            let state = self.nodes.entry(idx).or_default();
            let key = {
                let n = tree.node_mut(idx);
                n.flags.set(NodeFlags::HAS_MOTION);
                (n.surface_id, n.tag)
            };
            // Drop any pending speculative commit snapshots for this node so a subsequent
            // rollback cannot resurrect pre-reset motion state after `resetMotion()` succeeded.
            if !self.pending_txns.is_empty() {
                for txn in self.pending_txns.values_mut() {
                    txn.entries.remove(&key);
                }
            }

            let prev_eff = state.effective.take();
            let had_effective = prev_eff.is_some();
            if prev_eff.is_some() && state.last_emitted.is_none() {
                state.last_emitted = prev_eff;
            }
            if emit_cancel {
                // Prune any previously armed future end/iteration events before queuing cancels.
                state.due.retain(|d| d.at <= now + TIME_EPS);
                // Queue cancel events for active transitions and animations.
                if (state.events_mask & NUC_RN_MOTION_EVENT_TRANSITION_CANCEL) != 0 {
                    for r in &state.transitions.running {
                        if now < r.end() - TIME_EPS
                            && let Some(name) = r.prop.name()
                        {
                            state.due.push(DueEvent {
                                at: now,
                                kind: NUC_RN_MOTION_EVENT_TRANSITION_CANCEL,
                                style: Some(r.prop),
                                animation: 0,
                                name: name.to_owned(),
                                elapsed: (now - r.created - r.delay).max(0.0),
                            });
                        }
                    }
                }
                if (state.events_mask & NUC_RN_MOTION_EVENT_ANIMATION_CANCEL) != 0
                    && let Some(declared) = &state.declared
                {
                    for (item, run) in declared.animations.iter().zip(&state.animations.running) {
                        let elapsed = run.elapsed(now);
                        let delay = f64::from(item.delay) / 1000.0;
                        let end = animations::active_end(item);
                        if elapsed >= delay - TIME_EPS && end.is_none_or(|e| elapsed < e - TIME_EPS)
                        {
                            state.due.push(DueEvent {
                                at: now,
                                kind: NUC_RN_MOTION_EVENT_ANIMATION_CANCEL,
                                style: None,
                                animation: run.id,
                                name: item.name.clone(),
                                elapsed: (elapsed - delay).max(0.0),
                            });
                        }
                    }
                }
            } else {
                state.due.clear();
            }

            state.transitions.cancel_all();
            state.tr_extra.clear();
            state.animations.running.clear();
            state.anim_meta.clear();
            state.anim_tracks.clear();
            state.display_hold = None;
            state.skip_next_transition = true;
            state.reset_flush_pending = true;
            state.skip_until = now + RESET_SKIP_WINDOW_SECS;
            // Preserve `had_visual_only_frames`, `visual_dirty_mask`, and `last_emitted` so:
            // - visual-only transitions emit `VISUAL_ONLY | FINAL_SYNC` to snap platform views
            //   even when `prevShadowProps == finalShadowProps`;
            // - layout/text transitions emit a diff against `last_emitted` (updating ShadowTree
            //   from the mid-flight layout value back to target).

            if had_effective || state.last_emitted.is_some() {
                tree.node_mut(idx).flags.set(NodeFlags::DIRTY_RESOLVE);
            }
            self.refresh_active_entry(idx);
        }

        count
    }

    /// Processes motion transitions, `@starting-style`, `display: none` hold, and `@keyframes`
    /// during a cascade commit for node `idx`.
    /// Returns `(had_prev_effective, prev_effective_style)` and updates `NodeMotion::effective`.
    #[allow(clippy::too_many_arguments)]
    pub fn on_node_commit<S>(
        &mut self,
        idx: u32,
        node_flags: &mut NodeFlags,
        ancestor_hidden: bool,
        prev_target: Option<&ResolvedStyle>,
        new_target: &ResolvedStyle,
        motion_data: Option<&ResolvedMotionData>,
        starting_resolve: S,
        kf_ctx: &KeyframesCtx<'_>,
    ) -> Option<ResolvedStyle>
    where
        S: FnOnce() -> (ResolvedStyle, TransformChannels),
    {
        let now = self.now_s;
        let declared = motion_data.and_then(|d| d.declared.clone());
        let has_starting = motion_data.is_some_and(|d| d.has_starting);
        let new_channels = motion_data.map_or_else(TransformChannels::default, |d| d.channels.clone());

        let has_existing = node_flags.has(NodeFlags::HAS_MOTION) && self.nodes.contains_key(&idx);
        if !has_existing && declared.is_none() && !has_starting {
            return None;
        }

        let state = self.nodes.entry(idx).or_default();
        node_flags.set(NodeFlags::HAS_MOTION);

        let prev_effective = state.effective.take().or_else(|| state.last_emitted.take());
        let old_channels = std::mem::replace(&mut state.target_channels, new_channels.clone());
        let prev_was_none = prev_target.is_some_and(|p| {
            (p.patch.present_layout_mask & NUC_RN_LAYOUT_DISPLAY) != 0
                && p.patch.display == NUC_RN_DISPLAY_NONE
        });
        let was_hidden = state.hidden || prev_was_none;
        let first_commit = prev_target.is_none();

        // 1. `display: none` hold (CSS Display 4 §2.3)
        let to_none = (new_target.patch.present_layout_mask & NUC_RN_LAYOUT_DISPLAY) != 0
            && new_target.patch.display == NUC_RN_DISPLAY_NONE;
        if ancestor_hidden || !to_none {
            state.display_hold = None;
        } else {
            let keep_hold = match state.display_hold {
                Some((until, d)) if now < until - TIME_EPS => Some((until, d)),
                Some(_) => None,
                None if !was_hidden => {
                    let item = declared
                        .as_ref()
                        .and_then(|d| d.transition_for(StyleProp::Display))
                        .filter(|t| t.discrete && t.combined() > 0.0);
                    if !prev_was_none
                        && !first_commit
                        && let Some(item) = item
                    {
                        let prev_disp = prev_target.and_then(|p| {
                            if (p.patch.present_layout_mask & NUC_RN_LAYOUT_DISPLAY) != 0 {
                                Some(p.patch.display)
                            } else {
                                None
                            }
                        });
                        Some((now + f64::from(item.combined()) / 1000.0, prev_disp))
                    } else {
                        None
                    }
                }
                None => None,
            };
            state.display_hold = keep_hold;
        }

        let is_hidden = ancestor_hidden || (to_none && state.display_hold.is_none());
        state.hidden = is_hidden;

        if is_hidden && !was_hidden {
            // Node (or an ancestor) became `display: none`: cancel running transitions & animations.
            cancel_all_on_hide(state, now);
        }

        let is_entering = (first_commit || was_hidden) && !is_hidden;
        let skip_transitions = if state.skip_next_transition {
            if now > state.skip_until + TIME_EPS {
                // Reset expired without recycled props arriving: do not disable transitions forever.
                state.skip_next_transition = false;
                state.reset_flush_pending = false;
                false
            } else {
                let target_changed = prev_target.is_none_or(|prev_t| {
                    let mut probe = new_target.clone();
                    probe.diff_against(Some(prev_t))
                });
                if is_entering || target_changed {
                    state.skip_next_transition = false;
                    state.reset_flush_pending = false;
                } else if state.reset_flush_pending {
                    // Own reset flush commit: preserve skip_next_transition for the immediate
                    // recycled-props commit, then clear on any subsequent no-op commit.
                    state.reset_flush_pending = false;
                } else {
                    state.skip_next_transition = false;
                }
                true
            }
        } else {
            false
        };

        // 2. Transitions
        if !is_hidden && !skip_transitions {
            if is_entering && has_starting && declared.as_ref().is_some_and(|d| !d.transitions.is_empty()) {
                let (start_style, start_ch) = starting_resolve();
                run_starting_transitions(
                    state,
                    declared.as_deref(),
                    &start_style,
                    &start_ch,
                    new_target,
                    &new_channels,
                    now,
                );
            } else if !is_entering
                && let Some(prev_t) = prev_target
            {
                let old_ch_opt = if has_existing { Some(&old_channels) } else { None };
                run_change_transitions(
                    state,
                    declared.as_deref(),
                    prev_t,
                    old_ch_opt,
                    new_target,
                    &new_channels,
                    now,
                );
            } else if !is_entering && declared.is_none() && !state.transitions.is_empty() {
                let before_metas: Vec<(StyleProp, (f64, f64))> = state
                    .transitions
                    .running
                    .iter()
                    .map(|r| (r.prop, (r.created, r.delay)))
                    .collect();
                let cancelled = state.transitions.unmatched(None, &[], now);
                for (prop, _) in cancelled {
                    let before = before_metas
                        .iter()
                        .find(|(p, _)| *p == prop)
                        .map(|(_, m)| *m);
                    state.tr_extra.remove(&prop);
                    state.note_transition(prop, before, now);
                }
            }
        } else if skip_transitions {
            state.transitions.cancel_all();
            state.tr_extra.clear();
        }

        // 3. `@keyframes` Animations
        state.declared = declared.clone();
        if !is_hidden {
            let anim_items: &[AnimationItem] = declared
                .as_deref()
                .map_or(&[], |d| d.animations.as_slice());
            let prev_anim_meta = std::mem::take(&mut state.anim_meta);
            let changes = state.animations.update(anim_items, now, &mut self.next_anim_id);
            if !changes.stopped.is_empty()
                && (state.events_mask & NUC_RN_MOTION_EVENT_ANIMATION_CANCEL) != 0
            {
                for (run, raw_elapsed) in &changes.stopped {
                    let (delay_s, end_s) = prev_anim_meta
                        .iter()
                        .find(|(id, _, _)| *id == run.id)
                        .map_or((0.0, None), |(_, d, e)| (*d, *e));
                    // CSS Animations 1 §4.2: do not fire `animationcancel` if the animation
                    // had already finished (e.g. `fill-mode: forwards`) or had not yet started.
                    if *raw_elapsed >= delay_s - TIME_EPS
                        && end_s.is_none_or(|e| *raw_elapsed < e - TIME_EPS)
                    {
                        state.due.push(DueEvent {
                            at: now,
                            kind: NUC_RN_MOTION_EVENT_ANIMATION_CANCEL,
                            style: None,
                            animation: run.id,
                            name: run.name.clone(),
                            elapsed: (*raw_elapsed - delay_s).max(0.0),
                        });
                    }
                }
            }
            state.anim_meta = anim_items
                .iter()
                .zip(&state.animations.running)
                .map(|(item, run)| (run.id, f64::from(item.delay) / 1000.0, animations::active_end(item)))
                .collect();
            if anim_items.is_empty() {
                state.anim_tracks.clear();
            } else if let (Some(sheet), Some(mdata)) = (kf_ctx.sheet, motion_data) {
                state.anim_tracks = resolve_node_keyframes(
                    sheet.stylesheet(),
                    kf_ctx.media_bits,
                    anim_items,
                    &mdata.decls,
                    kf_ctx.vars,
                    mdata.used_dark,
                    mdata.rtl,
                    kf_ctx,
                );
            }
            if changes.any() || !anim_items.is_empty() {
                state.arm_animations(now);
            }
        } else {
            state.animations.running.clear();
            state.anim_meta.clear();
            state.anim_tracks.clear();
        }

        // 4. Compute effective style at `now`
        let next_effective = state.evaluate_effective(new_target, now);
        state.effective = next_effective;

        // Preserve `had_visual_only_frames` and `visual_dirty_mask` across commits so an
        // abrupt cancellation/reset or return to the pre-animation value still triggers the
        // `VISUAL_ONLY | FINAL_SYNC` UI-thread flush (prevShadowProps may equal finalShadowProps).
        let should_gc = state.can_gc();

        self.refresh_active_entry(idx);

        if should_gc {
            self.nodes.remove(&idx);
            self.remove_active(idx);
            node_flags.clear(NodeFlags::HAS_MOTION);
        }

        prev_effective
    }

    /// Queries the next wake mode and delay (ms) at `now_ms`. O(1) when idle.
    pub fn get_schedule(&self, now_ms: f64) -> NucRnMotionSchedule {
        if self.active_indices.is_empty() {
            return NucRnMotionSchedule::default();
        }
        let now = if now_ms.is_finite() {
            (now_ms / 1000.0).max(self.now_s)
        } else {
            self.now_s
        };
        let mut every_frame = false;
        let mut earliest: Option<f64> = None;
        let mut active_count = 0u32;

        for &idx in &self.active_indices {
            let Some(state) = self.nodes.get(&idx) else {
                continue;
            };
            let (ef, once) = state.wake_requirement(now);
            if ef || once.is_some() {
                active_count += 1;
            }
            if ef {
                every_frame = true;
            }
            if let Some(t) = once {
                earliest = Some(match earliest {
                    Some(cur) => cur.min(t),
                    None => t,
                });
            }
        }

        if every_frame {
            NucRnMotionSchedule {
                struct_size: std::mem::size_of::<NucRnMotionSchedule>() as u32,
                mode: NUC_RN_WAKE_EVERY_FRAME,
                _pad: [0; 3],
                delay_ms: 0.0,
                active_nodes: active_count,
                _pad2: 0,
            }
        } else if let Some(t) = earliest {
            NucRnMotionSchedule {
                struct_size: std::mem::size_of::<NucRnMotionSchedule>() as u32,
                mode: NUC_RN_WAKE_ONCE,
                _pad: [0; 3],
                delay_ms: ((t - now).max(0.0) * 1000.0),
                active_nodes: active_count,
                _pad2: 0,
            }
        } else {
            NucRnMotionSchedule {
                struct_size: std::mem::size_of::<NucRnMotionSchedule>() as u32,
                mode: NUC_RN_WAKE_OFF,
                _pad: [0; 3],
                delay_ms: 0.0,
                active_nodes: 0,
                _pad2: 0,
            }
        }
    }

    /// Advances all active transitions, `@keyframes`, discrete holds, and events to `now_ms`.
    pub fn tick<FF, EF>(
        &mut self,
        tree: &mut Tree,
        now_ms: f64,
        mut frame_cb: FF,
        mut event_cb: EF,
    ) -> (u32, NucRnMotionSchedule)
    where
        FF: FnMut(&NucRnStylePatch, u32),
        EF: FnMut(&NucRnMotionEvent),
    {
        self.set_now_ms(now_ms);
        self.last_tick_now_s = Some(self.now_s);
        if self.active_indices.is_empty() {
            return (0, NucRnMotionSchedule::default());
        }

        let now = self.now_s;
        self.tick_scratch.clear();
        self.tick_scratch.extend_from_slice(&self.active_indices);
        let scratch_len = self.tick_scratch.len();
        let mut emitted_frames = 0u32;
        let mut events_to_emit: Vec<(i32, i32, u8, String, f64)> = Vec::new();
        let mut to_gc: Vec<u32> = Vec::new();
        let mut newly_hidden_roots: Vec<u32> = Vec::new();

        for i in 0..scratch_len {
            let idx = self.tick_scratch[i];
            if idx as usize >= tree.nodes.len() || !tree.node(idx).flags.has(NodeFlags::ALIVE) {
                self.nodes.remove(&idx);
                self.remove_active(idx);
                continue;
            }
            let (surface_id, tag, kind) = {
                let n = tree.node(idx);
                (n.surface_id, n.tag, n.kind)
            };
            let Some(base_target) = tree.node(idx).resolved.as_deref() else {
                // Node has no resolved style yet (e.g. removed or empty).
                if let Some(state) = self.nodes.get_mut(&idx) {
                    drain_due_events(state, surface_id, tag, now, &mut events_to_emit);
                    self.refresh_active_entry(idx);
                }
                continue;
            };

            let Some(state) = self.nodes.get_mut(&idx) else {
                self.remove_active(idx);
                continue;
            };

            // 1. Prune ended transitions and expired display holds.
            state.transitions.prune(now + TIME_EPS);
            state
                .tr_extra
                .retain(|prop, _| state.transitions.running.iter().any(|r| r.prop == *prop));

            let mut display_hold_expired = false;
            if let Some((until, _)) = state.display_hold
                && now >= until - TIME_EPS
            {
                state.display_hold = None;
                state.hidden = true;
                cancel_all_on_hide(state, now);
                display_hold_expired = true;
                newly_hidden_roots.push(idx);
            }

            // 2. Evaluate new effective style at `now`.
            let prev_reset_emitted = state.last_emitted.take();
            let had_reset_sync = prev_reset_emitted.is_some();
            let prev_emitted_owned = state.effective.take().or(prev_reset_emitted);
            let prev_ref = prev_emitted_owned.as_ref().unwrap_or(base_target);

            let next_effective = state.evaluate_effective(base_target, now);
            let mut next_for_diff = next_effective.clone().unwrap_or_else(|| base_target.clone());
            next_for_diff.patch.surface_id = surface_id;
            next_for_diff.patch.tag = tag;

            let diff_changed = next_for_diff.diff_against(Some(prev_ref));

            let still_animating = !state.transitions.is_empty()
                || state.display_hold.is_some()
                || state.has_running_active_animation(now);

            let settled_after_visual = !still_animating && state.had_visual_only_frames;
            let settled_after_reset = !still_animating && had_reset_sync;

            // Store updated effective style BEFORE calling frame_cb so `get_resolved` sees it.
            state.effective = next_effective;

            if diff_changed || settled_after_visual || settled_after_reset || display_hold_expired {
                let mut c_patch = next_for_diff.as_c_patch();
                if settled_after_visual {
                    // Ensure FINAL_SYNC always includes every visual bit touched by direct UI updates
                    // so reversing to the starting value (e.g. 1.0 -> 0.5 -> 1.0) updates [view props].
                    let present_dirty = state.visual_dirty_mask & c_patch.present_visual_mask;
                    let reset_dirty = state.visual_dirty_mask & !c_patch.present_visual_mask;
                    c_patch.changed_visual_mask |= present_dirty;
                    c_patch.reset_visual_mask |= reset_dirty;
                }

                let has_layout_or_text = (c_patch.changed_layout_mask | c_patch.reset_layout_mask)
                    != 0
                    || (c_patch.changed_text_mask | c_patch.reset_text_mask) != 0;
                let can_visual_fast = matches!(
                    kind,
                    ComponentKind::View
                        | ComponentKind::Pressable
                        | ComponentKind::ScrollView
                        | ComponentKind::Image
                        | ComponentKind::Text
                );

                let mut frame_flags = 0u32;
                if !has_layout_or_text && can_visual_fast {
                    frame_flags |= NUC_RN_MOTION_FRAME_VISUAL_ONLY;
                    state.visual_dirty_mask |=
                        c_patch.changed_visual_mask | c_patch.reset_visual_mask;
                    if still_animating {
                        state.had_visual_only_frames = true;
                    }
                } else {
                    frame_flags |= NUC_RN_MOTION_FRAME_LAYOUT;
                    state.had_visual_only_frames = false;
                    state.visual_dirty_mask = 0;
                }

                if settled_after_visual || settled_after_reset {
                    frame_flags |= NUC_RN_MOTION_FRAME_FINAL_SYNC;
                    state.had_visual_only_frames = false;
                    state.visual_dirty_mask = 0;
                }

                emitted_frames += 1;
                frame_cb(&c_patch, frame_flags);
            }

            // 3. Collect due events (and re-arm next iteration event if an iteration fired).
            let fired_iteration =
                drain_due_events(state, surface_id, tag, now, &mut events_to_emit);
            if fired_iteration {
                state.arm_animations(now + TIME_EPS);
            }

            let can_gc = state.can_gc();
            self.refresh_active_entry(idx);
            if can_gc {
                to_gc.push(idx);
            }
        }

        // Propagate newly expired `display: none` holds to descendants so child animations stop.
        for root_idx in newly_hidden_roots {
            let mut stack = tree.node(root_idx).children.clone();
            while let Some(c_idx) = stack.pop() {
                if c_idx as usize >= tree.nodes.len() || !tree.node(c_idx).flags.has(NodeFlags::ALIVE) {
                    continue;
                }
                if !tree.node(c_idx).children.is_empty() {
                    stack.extend_from_slice(&tree.node(c_idx).children);
                }
                if let Some(c_state) = self.nodes.get_mut(&c_idx)
                    && !c_state.hidden
                {
                    c_state.hidden = true;
                    cancel_all_on_hide(c_state, now);
                    c_state.effective = None;
                    let (csid, ctag) = {
                        let cn = tree.node(c_idx);
                        (cn.surface_id, cn.tag)
                    };
                    drain_due_events(c_state, csid, ctag, now, &mut events_to_emit);
                    self.refresh_active_entry(c_idx);
                }
            }
        }

        for idx in to_gc {
            self.nodes.remove(&idx);
            self.remove_active(idx);
            if (idx as usize) < tree.nodes.len() {
                tree.node_mut(idx).flags.clear(NodeFlags::HAS_MOTION);
            }
        }

        // Emit events in chronological order after frame updates.
        for (surface_id, tag, kind, name, elapsed_time) in &events_to_emit {
            let ev = NucRnMotionEvent {
                surface_id: *surface_id,
                tag: *tag,
                kind: *kind,
                _pad: [0; 3],
                name_len: name.len() as u32,
                name: name.as_ptr().cast::<c_char>(),
                elapsed_time: *elapsed_time,
            };
            event_cb(&ev);
        }

        let schedule = self.get_schedule(now_ms);
        (emitted_frames, schedule)
    }

    fn refresh_active_entry(&mut self, idx: u32) {
        let now = self.now_s;
        let needs = self
            .nodes
            .get(&idx)
            .is_some_and(|s| s.has_active_work(now));
        if let Some(state) = self.nodes.get_mut(&idx) {
            if needs && !state.listed_active {
                state.listed_active = true;
                self.active_indices.push(idx);
            } else if !needs && state.listed_active {
                state.listed_active = false;
                self.remove_active(idx);
            }
        } else if !needs {
            self.remove_active(idx);
        }
    }

    fn remove_active(&mut self, idx: u32) {
        if let Some(pos) = self.active_indices.iter().position(|&x| x == idx) {
            self.active_indices.swap_remove(pos);
        }
    }
}

fn drain_due_events(
    state: &mut NodeMotion,
    surface_id: i32,
    tag: i32,
    now: f64,
    out: &mut Vec<(i32, i32, u8, String, f64)>,
) -> bool {
    if state.due.is_empty() {
        return false;
    }
    let mut fired_iter = false;
    let mut ready: Vec<DueEvent> = Vec::new();
    let mut i = 0;
    while i < state.due.len() {
        if state.due[i].at <= now + TIME_EPS {
            ready.push(state.due.swap_remove(i));
        } else {
            i += 1;
        }
    }
    ready.sort_by(|a, b| a.at.total_cmp(&b.at).then_with(|| a.kind.cmp(&b.kind)));
    for d in ready {
        if d.kind == NUC_RN_MOTION_EVENT_ANIMATION_ITERATION {
            fired_iter = true;
        }
        out.push((surface_id, tag, d.kind, d.name, d.elapsed));
    }
    fired_iter
}

fn cancel_all_on_hide(state: &mut NodeMotion, now: f64) {
    if (state.events_mask & NUC_RN_MOTION_EVENT_TRANSITION_CANCEL) != 0 {
        for r in &state.transitions.running {
            if now < r.end() - TIME_EPS
                && let Some(name) = r.prop.name()
            {
                state.due.push(DueEvent {
                    at: now,
                    kind: NUC_RN_MOTION_EVENT_TRANSITION_CANCEL,
                    style: Some(r.prop),
                    animation: 0,
                    name: name.to_owned(),
                    elapsed: (now - r.created - r.delay).max(0.0),
                });
            }
        }
    }
    if (state.events_mask & NUC_RN_MOTION_EVENT_ANIMATION_CANCEL) != 0
        && let Some(declared) = &state.declared
    {
        for (item, run) in declared.animations.iter().zip(&state.animations.running) {
            let elapsed = run.elapsed(now);
            let delay = f64::from(item.delay) / 1000.0;
            let end = animations::active_end(item);
            if elapsed >= delay - TIME_EPS && end.is_none_or(|e| elapsed < e - TIME_EPS) {
                state.due.push(DueEvent {
                    at: now,
                    kind: NUC_RN_MOTION_EVENT_ANIMATION_CANCEL,
                    style: None,
                    animation: run.id,
                    name: item.name.clone(),
                    elapsed: (elapsed - delay).max(0.0),
                });
            }
        }
    }
    state.transitions.cancel_all();
    state.tr_extra.clear();
    state.animations.running.clear();
    state.anim_meta.clear();
    state.anim_tracks.clear();
    state.due.retain(|d| d.at <= now + TIME_EPS);
}

/// For `StyleProp::Visibility`, CSS Transitions 1 §7.1 interpolates it without requiring
/// `transition-behavior: allow-discrete`, so provide a discrete-enabled `Declared` view
/// to `css_motion::Transitions` while `evaluate_effective` applies exact CSS `visibility` rules.
fn effective_declared_for_prop<'a>(
    prop: StyleProp,
    declared: Option<&'a Declared>,
    scratch: &'a mut Option<Declared>,
) -> Option<&'a Declared> {
    if prop == StyleProp::Visibility
        && let Some(d) = declared
        && let Some(item) = d.transition_for(StyleProp::Visibility)
        && !item.discrete
        && item.combined() > 0.0
    {
        let mut vis_item = item.clone();
        vis_item.discrete = true;
        *scratch = Some(Declared {
            transitions: vec![vis_item],
            animations: Vec::new(),
        });
        return scratch.as_ref();
    }
    declared
}

fn run_starting_transitions(
    state: &mut NodeMotion,
    declared: Option<&Declared>,
    start_style: &ResolvedStyle,
    start_ch: &TransformChannels,
    target_style: &ResolvedStyle,
    target_ch: &TransformChannels,
    now: f64,
) {
    for &prop in TRACKED_PROPS {
        if prop == StyleProp::Display {
            continue;
        }
        let before = extract_value(prop, start_style, Some(start_ch));
        let after = extract_value(prop, target_style, Some(target_ch));
        if before == after {
            continue;
        }
        let (before_sv, after_sv) = make_transition_pair_sv(prop, &before, &after, false);
        let mut vis_decl = None;
        let decl_for_prop = effective_declared_for_prop(prop, declared, &mut vis_decl);
        let decision = state
            .transitions
            .change(decl_for_prop, prop, &before_sv, &after_sv, now);
        match decision {
            Decision::Start(_) => {
                state.tr_extra.insert(
                    prop,
                    RnTransitionExtra {
                        from: before.clone(),
                        to: after,
                        last_sampled: Some(before),
                        discrete_flip_at: None,
                    },
                );
                state.note_transition(prop, None, now);
            }
            Decision::Hold { at } => {
                if prop == StyleProp::Visibility {
                    state.tr_extra.insert(
                        prop,
                        RnTransitionExtra {
                            from: before.clone(),
                            to: after,
                            last_sampled: Some(before),
                            discrete_flip_at: Some(at),
                        },
                    );
                    state.note_transition(prop, None, now);
                } else {
                    // CSS Transitions 2 §3.3: discrete transitions don't hold on @starting-style.
                    state.transitions.forget(prop);
                }
            }
            Decision::Jump | Decision::Nothing | Decision::Kept => {}
        }
    }
}

fn run_change_transitions(
    state: &mut NodeMotion,
    declared: Option<&Declared>,
    prev_target: &ResolvedStyle,
    old_ch: Option<&TransformChannels>,
    new_target: &ResolvedStyle,
    new_ch: &TransformChannels,
    now: f64,
) {
    state.transitions.prune(now + TIME_EPS);
    state
        .tr_extra
        .retain(|p, _| state.transitions.running.iter().any(|r| r.prop == *p));

    let mut changed_props: Vec<StyleProp> = Vec::new();

    for &prop in TRACKED_PROPS {
        if prop == StyleProp::Display {
            continue;
        }
        let before = extract_value(prop, prev_target, old_ch);
        let after = extract_value(prop, new_target, Some(new_ch));
        let running_ref = state.transitions.running.iter().find(|r| r.prop == prop);
        let has_running = running_ref.is_some();
        let running_discrete = running_ref.is_some_and(|r| r.discrete);
        if before == after && !has_running {
            continue;
        }
        if before != after {
            changed_props.push(prop);
        }

        // Snapshot current on-screen value & velocity of any in-flight transition BEFORE mutating.
        let before_meta = state.transition_meta(prop);
        let in_flight_info = state.transitions.running.iter().find(|r| r.prop == prop).map(|r| {
            let p = r.progress(now);
            let cur_rn = state.tr_extra.get(&prop).map(|ex| {
                if r.prop == StyleProp::Visibility {
                    if now <= r.starts_at() + TIME_EPS {
                        ex.from.clone()
                    } else {
                        interpolate(prop, &ex.from, &ex.to, p)
                    }
                } else if r.discrete {
                    let flip_at = ex.discrete_flip_at.unwrap_or(r.end());
                    if now < flip_at - TIME_EPS {
                        ex.from.clone()
                    } else {
                        ex.to.clone()
                    }
                } else if now <= r.starts_at() + TIME_EPS {
                    ex.from.clone()
                } else {
                    interpolate(prop, &ex.from, &ex.to, p)
                }
            });
            let h = 1e-4;
            let rate = if now > r.starts_at() && now < r.end() {
                (r.progress(now + h) - r.progress(now - h)) / (2.0 * h)
            } else {
                0.0
            };
            (cur_rn, rate)
        });

        let old_extra = state.tr_extra.get(&prop).cloned();
        let (before_sv, after_sv) = make_transition_pair_sv(prop, &before, &after, running_discrete);
        let mut vis_decl = None;
        let decl_for_prop = effective_declared_for_prop(prop, declared, &mut vis_decl);
        let decision = state
            .transitions
            .change(decl_for_prop, prop, &before_sv, &after_sv, now);

        match decision {
            Decision::Start(_) => {
                let start_from = in_flight_info
                    .as_ref()
                    .and_then(|(c, _)| c.clone())
                    .unwrap_or_else(|| before.clone());

                // Enable spring velocity inheritance for `StyleProp::Transform` as well.
                if prop == StyleProp::Transform
                    && let Some((_, old_rate)) = in_flight_info
                    && old_rate != 0.0
                    && let Some(old_ex) = &old_extra
                    && let Some(new_r) =
                        state.transitions.running.iter_mut().find(|r| r.prop == prop)
                    && let Easing::Spring(bounce) = new_r.easing
                    && new_r.v0 == 0.0
                {
                    let share = transform_spring_velocity_share(
                        &old_ex.from,
                        &old_ex.to,
                        &start_from,
                        &after,
                        old_rate,
                    );
                    if share != 0.0 && share.is_finite() {
                        new_r.v0 = share;
                        let s = css_motion::easing::Spring::new(
                            new_r.eased_over.max(0.0),
                            f64::from(bounce),
                        );
                        if new_r.eased_over > 0.0 {
                            new_r.duration = s.settle_time(share, 1e-3);
                        }
                    }
                }

                state.tr_extra.insert(
                    prop,
                    RnTransitionExtra {
                        from: start_from.clone(),
                        to: after,
                        last_sampled: Some(start_from),
                        discrete_flip_at: None,
                    },
                );
                state.note_transition(prop, before_meta, now);
            }
            Decision::Hold { at } => {
                let start_from = in_flight_info
                    .as_ref()
                    .and_then(|(c, _)| c.clone())
                    .unwrap_or_else(|| before.clone());
                state.tr_extra.insert(
                    prop,
                    RnTransitionExtra {
                        from: start_from.clone(),
                        to: after,
                        last_sampled: Some(start_from),
                        discrete_flip_at: Some(at),
                    },
                );
                state.note_transition(prop, before_meta, now);
            }
            Decision::Jump | Decision::Nothing => {
                state.tr_extra.remove(&prop);
                state.note_transition(prop, before_meta, now);
            }
            Decision::Kept => {}
        }
    }

    changed_props.sort_by_key(|p| p.code());
    let before_metas: Vec<(StyleProp, (f64, f64))> = state
        .transitions
        .running
        .iter()
        .map(|r| (r.prop, (r.created, r.delay)))
        .collect();
    let unmatched = state.transitions.unmatched(declared, &changed_props, now);
    for (prop, _) in unmatched {
        let before = before_metas
            .iter()
            .find(|(p, _)| *p == prop)
            .map(|(_, m)| *m);
        state.tr_extra.remove(&prop);
        state.note_transition(prop, before, now);
    }
}

/// Builds `(before_sv, after_sv)` for `css_motion::Transitions::change`, using a stable
/// deterministic token hash for discrete/non-interpolable values so reversal detection before
/// 50% and unrelated commits work accurately.
fn make_transition_pair_sv(
    prop: StyleProp,
    before: &RnAnimValue,
    after: &RnAnimValue,
    running_discrete: bool,
) -> (css_paint::StyleValue, css_paint::StyleValue) {
    let use_discrete_tokens = prop == StyleProp::Visibility
        || css_motion::interp::kind(prop).is_none()
        || !rn_interpolable(prop, before, after)
        || (running_discrete && (before == after || !rn_interpolable(prop, before, after)));
    if use_discrete_tokens {
        let ta = discrete_token(before);
        let mut tb = discrete_token(after);
        if before != after && ta == tb {
            tb = tb.wrapping_add(1);
        }
        return (css_paint::StyleValue::Int(ta), css_paint::StyleValue::Int(tb));
    }
    (
        to_css_motion_value(prop, before),
        to_css_motion_value(prop, after),
    )
}

#[allow(clippy::too_many_arguments)]
fn resolve_node_keyframes(
    sheet: &StyleSheet,
    media_bits: &[bool],
    items: &[AnimationItem],
    node_decls: &[Decl],
    vars: &Vars,
    used_dark: bool,
    rtl: bool,
    kf_ctx: &KeyframesCtx<'_>,
) -> Vec<Option<ResolvedRnAnim>> {
    let holds = |m: u16| media_bits.get(usize::from(m)).copied().unwrap_or(false);
    items
        .iter()
        .map(|item| {
            let rule = sheet
                .keyframes
                .iter()
                .enumerate()
                .filter(|(_, k)| k.name == item.name && k.media.is_none_or(holds))
                .max_by_key(|(i, k)| (k.layer.map_or(u32::MAX, u32::from), *i))?
                .1;

            struct RawBlock {
                offset: f32,
                easing: Option<Easing>,
                values: Vec<(StyleProp, RnAnimValue)>,
            }

            let mut blocks: Vec<RawBlock> = Vec::new();
            let mut all_props: Vec<StyleProp> = Vec::new();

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
                let own = crate::resolve::resolve_fabric(&own, vars, used_dark, rtl)
                    .decls
                    .into_owned();

                let easing = own.iter().rev().find_map(|d| match d {
                    Decl::AnimationTimingFunction(list) => list.first().cloned(),
                    _ => None,
                });

                let mut props: Vec<StyleProp> = Vec::new();
                for d in &own {
                    let p = d.prop();
                    if matches!(p.kind(), StyleKind::Transition | StyleKind::Motion)
                        || matches!(d, Decl::Wide(..))
                    {
                        continue;
                    }
                    if TRACKED_PROPS.contains(&p) && !props.contains(&p) {
                        props.push(p);
                    }
                }
                if props.is_empty() {
                    continue;
                }

                let (frame_style, frame_ch) = resolve_keyframe_decls(
                    node_decls,
                    &own,
                    vars,
                    kf_ctx.parent_inherited,
                    kf_ctx.parent_em,
                    kf_ctx.base_lens,
                    kf_ctx.kind,
                    kf_ctx.font_scale,
                    used_dark,
                    kf_ctx.high_contrast,
                    rtl,
                    kf_ctx.color_roles,
                );

                let values: Vec<(StyleProp, RnAnimValue)> = props
                    .iter()
                    .map(|&p| (p, extract_value(p, &frame_style, Some(&frame_ch))))
                    .collect();

                for &p in &props {
                    if !all_props.contains(&p) {
                        all_props.push(p);
                    }
                }

                for &offset in &block.offsets {
                    blocks.push(RawBlock {
                        offset,
                        easing: easing.clone(),
                        values: values.clone(),
                    });
                }
            }

            // Stable sort by offset so later blocks at the same offset win (CSS Animations 1 §3).
            blocks.sort_by(|a, b| a.offset.total_cmp(&b.offset));
            all_props.sort_by_key(|p| p.code());

            let tracks: Vec<RnAnimTrack> = all_props
                .into_iter()
                .map(|prop| {
                    let mut frames: Vec<RnAnimFrame> = Vec::new();
                    for b in &blocks {
                        let Some((_, val)) = b.values.iter().rev().find(|(p, _)| *p == prop) else {
                            continue;
                        };
                        let curve = css_motion::segment_curve(b.easing.as_ref().unwrap_or(&item.easing));
                        match frames.last_mut() {
                            Some(last) if (last.offset - b.offset).abs() <= 1e-6 => {
                                last.value = Some(val.clone());
                                if b.easing.is_some() {
                                    last.curve = curve;
                                }
                            }
                            _ => frames.push(RnAnimFrame {
                                offset: b.offset,
                                curve,
                                value: Some(val.clone()),
                            }),
                        }
                    }
                    let implicit = |offset: f32| RnAnimFrame {
                        offset,
                        curve: css_motion::segment_curve(&item.easing),
                        value: None,
                    };
                    if frames.first().is_none_or(|f| f.offset > 0.0) {
                        frames.insert(0, implicit(0.0));
                    }
                    if frames.last().is_none_or(|f| f.offset < 1.0) {
                        frames.push(implicit(1.0));
                    }
                    RnAnimTrack { prop, frames }
                })
                .collect();

            Some(ResolvedRnAnim { tracks })
        })
        .collect()
}

fn sample_rn_track(
    track: &RnAnimTrack,
    progress: f64,
    underlying: &RnAnimValue,
    composition: Composition,
) -> RnAnimValue {
    let frames = &track.frames;
    let Some(last) = frames.len().checked_sub(1) else {
        return underlying.clone();
    };
    let from_idx = frames
        .partition_point(|f| f64::from(f.offset) <= progress)
        .saturating_sub(1);

    let resolve_frame = |f: &RnAnimFrame| -> RnAnimValue {
        match &f.value {
            Some(v) => compose_rn(track.prop, underlying, v, composition),
            None => underlying.clone(),
        }
    };

    if from_idx == last {
        return resolve_frame(&frames[last]);
    }
    let a = &frames[from_idx];
    let b = &frames[from_idx + 1];
    let span = f64::from(b.offset) - f64::from(a.offset);
    let t = if span > 0.0 {
        ((progress - f64::from(a.offset)) / span).clamp(0.0, 1.0)
    } else {
        1.0
    };
    let eased = sample::curve(&a.curve, t);
    let va = resolve_frame(a);
    let vb = resolve_frame(b);
    interpolate(track.prop, &va, &vb, eased)
}
