//! Full profile (`--features full`) state for `@nucss/rn`:
//! Taffy island layout, `@container` size/style queries, pull `CssPaint` wire bytes,
//! pull `CssMotion` wire bytes, and smart `FormsView` flattening.
//!
//! Zero `unsafe` code, zero `thread_local!` state.

pub mod container;
pub mod layout;
pub mod layout_motion;
pub mod paint_motion;
#[cfg(test)]
mod block_passthrough_fuzz;

use std::sync::Arc;

use css_layout::{Calcs, Facts};
use css_match::{FxHashMap, FxHashSet, Sheet};
use css_motion::{Declared, Record, Transitions, animations::Animations};
use css_paint::{BoxNeeds, Geom, StyleValue};
use css_schema::{self as schema, ContainerType, Style as Decl, StyleProp};
use css_values::Lens;
use css_vars::Vars;

use crate::node::{ComponentKind, NO_NODE, NodeFlags, RnNode};
use crate::patch::*;
use crate::tree::{ROOT_IDX, Tree};

pub(crate) const FULL_TIME_EPS: f64 = 1e-6;
pub(crate) const FULL_RESET_SKIP_WINDOW_SECS: f64 = 0.5;

/// Scheduled CSS transition / animation DOM event for a `CssView` node (fired via `WAKE_ONCE`).
#[derive(Clone, Debug)]
pub struct FullDueEvent {
    pub at: f64,
    pub kind: u8,
    pub style: Option<StyleProp>,
    pub animation: u32,
    pub name: String,
    pub elapsed: f64,
}

/// Per-`CssView` native-compositor motion state (allocated only when the node has motion).
#[derive(Clone, Debug, Default)]
pub struct FullNodeMotion {
    pub declared: Option<Arc<Declared>>,
    pub transitions: Transitions,
    pub animations: Animations,
    pub sent_animations: Vec<css_motion::Animation>,
    pub prev_paint_list: Vec<(StyleProp, StyleValue)>,
    pub first_styled: bool,
    pub starting_decls: Box<[Decl]>,
    pub animations_due: bool,
    pub anim_decls: Box<[Decl]>,
    pub anim_vars: Option<Vars>,
    pub anim_used_dark: bool,
    pub anim_rtl: bool,
    /// Discrete transition values held until flip timestamp (seconds):
    /// `(prop, old_value, new_value, flip_at_s)`.
    pub held: Vec<(StyleProp, StyleValue, StyleValue, f64)>,
    /// Bitmask of subscribed CSS motion events (`NUC_RN_MOTION_EVENT_*`).
    pub events_mask: u8,
    /// Pending timed CSS transition / animation events for `WAKE_ONCE` delivery.
    pub due: Vec<FullDueEvent>,
    /// Snapshot of `(run_id, delay_s, active_end_s)` for currently running animations so
    /// `AnimationCancel` excludes already-finished or not-yet-started animations and subtracts delay.
    pub anim_meta: Vec<(u32, f64, Option<f64>)>,
    /// Armed by `resetMotion()` so the next style update within `skip_until` snaps cleanly.
    pub skip_next_transition: bool,
    pub skip_until: f64,
    pub hidden: bool,
    /// Target Taffy `LayoutStyle` from CSS while layout transitions are running (its `calc()`
    /// handles live in `FullNodeData::calcs`).
    pub layout_target: Option<taffy::LayoutStyle>,
    /// `Calcs` handles allocated by `layout_motion::step_transitions` for the in-flight
    /// `FullNodeData::layout_style`.
    pub layout_calcs: Vec<u32>,
    /// True while at least one layout transition is actively stepping (needs `WAKE_CONTINUOUS`).
    pub layout_frames: bool,
    /// Earliest future start timestamp (clock seconds) among delayed layout transitions.
    pub layout_wake: Option<f64>,
}

impl FullNodeMotion {
    pub fn holds(&self) -> bool {
        !self.held.is_empty()
    }

    pub fn needs_wake(&self) -> bool {
        !self.held.is_empty()
            || !self.due.is_empty()
            || self.layout_frames
            || self.layout_wake.is_some()
    }

    pub fn is_empty(&self) -> bool {
        self.declared.is_none()
            && self.transitions.is_empty()
            && self.animations.is_empty()
            && self.sent_animations.is_empty()
            && self.starting_decls.is_empty()
            && !self.animations_due
            && self.held.is_empty()
            && self.events_mask == 0
            && self.due.is_empty()
            && !self.skip_next_transition
            && !self.hidden
            && self.layout_target.is_none()
            && self.layout_calcs.is_empty()
            && !self.layout_frames
            && self.layout_wake.is_none()
    }

    pub(crate) fn transition_meta(&self, prop: StyleProp) -> Option<(f64, f64)> {
        self.transitions
            .running
            .iter()
            .find(|r| r.prop == prop)
            .map(|r| (r.created, r.delay))
    }

    pub(crate) fn note_transition(
        &mut self,
        prop: StyleProp,
        before: Option<(f64, f64)>,
        now: f64,
    ) {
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
        self.due
            .retain(|d| d.style != Some(prop) || d.at <= now + FULL_TIME_EPS);
        let mut push = |kind: u8, at: f64, elapsed: f64| {
            if (self.events_mask & kind) != 0 {
                self.due.push(FullDueEvent {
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

    pub(crate) fn arm_animations(&mut self, now: f64) {
        self.due
            .retain(|d| d.animation == 0 || d.at <= now + FULL_TIME_EPS);
        if (self.events_mask & NUC_RN_MOTION_EVENTS_ANIMATIONS) == 0 || self.hidden {
            return;
        }
        let Some(declared) = self.declared.clone() else {
            return;
        };
        let mut next: Vec<FullDueEvent> = Vec::new();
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
                    next.push(FullDueEvent {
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
            if elapsed < begin - FULL_TIME_EPS
                || ((elapsed - begin).abs() <= FULL_TIME_EPS
                    && run.started + begin >= now - FULL_TIME_EPS)
            {
                push(
                    NUC_RN_MOTION_EVENT_ANIMATION_START,
                    (begin - elapsed).max(0.0),
                    (-delay).max(0.0),
                );
            }
            let end = css_motion::animations::active_end(item);
            if duration > 0.0 {
                let k = ((elapsed - delay) / duration).floor().max(0.0) + 1.0;
                if iterations < 0.0 || k < iterations - FULL_TIME_EPS {
                    let after = delay + k * duration - elapsed;
                    if after > -FULL_TIME_EPS {
                        push(
                            NUC_RN_MOTION_EVENT_ANIMATION_ITERATION,
                            after.max(0.0),
                            k * duration,
                        );
                    }
                }
            }
            if let Some(end) = end
                && end > elapsed - FULL_TIME_EPS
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

    /// Updates running `@keyframes` animations via `Animations::update`, queuing CSS Animations 1
    /// §4.2 `animationcancel` events strictly for stopped animations that had started and not yet
    /// finished (using `run.name` and subtracting `delay_s`), then re-arms future animation events.
    pub(crate) fn update_animations(
        &mut self,
        anim_items: &[css_motion::AnimationItem],
        now_s: f64,
        next_anim_id: &mut u32,
    ) {
        if *next_anim_id == 0 {
            *next_anim_id = 1;
        }
        let prev_anim_meta = std::mem::take(&mut self.anim_meta);
        let changes = self.animations.update(anim_items, now_s, next_anim_id);
        if !changes.stopped.is_empty()
            && (self.events_mask & NUC_RN_MOTION_EVENT_ANIMATION_CANCEL) != 0
        {
            for (run, raw_elapsed) in &changes.stopped {
                let (delay_s, end_s) = prev_anim_meta
                    .iter()
                    .find(|(id, _, _)| *id == run.id)
                    .map_or((0.0, None), |(_, d, e)| (*d, *e));
                if *raw_elapsed >= delay_s - FULL_TIME_EPS
                    && end_s.is_none_or(|e| *raw_elapsed < e - FULL_TIME_EPS)
                {
                    self.due.push(FullDueEvent {
                        at: now_s,
                        kind: NUC_RN_MOTION_EVENT_ANIMATION_CANCEL,
                        style: None,
                        animation: run.id,
                        name: run.name.clone(),
                        elapsed: (*raw_elapsed - delay_s).max(0.0),
                    });
                }
            }
        }
        self.anim_meta = anim_items
            .iter()
            .zip(&self.animations.running)
            .map(|(item, run)| {
                (
                    run.id,
                    f64::from(item.delay) / 1000.0,
                    css_motion::animations::active_end(item),
                )
            })
            .collect();
        self.arm_animations(now_s);
    }
}

/// Optional Taffy, `@container`, `CssPaint` wire, and `CssMotion` wire state stored behind
/// `Option<Box<FullNodeData>>` on `RnNode` (allocated only for `CssView` nodes and direct
/// foreign children inside a Taffy island).
#[derive(Debug)]
pub struct FullNodeData {
    // --- Taffy layout ---
    pub layout_style: taffy::LayoutStyle,
    pub calcs: Vec<u32>,
    pub cache: taffy::Cache,
    pub layout: taffy::Layout,
    pub detailed_info: taffy::DetailedLayoutInfo,
    pub hoisted: Vec<u32>,
    pub layout_children: Vec<u32>,
    pub has_custom_layout_children: bool,
    pub facts: Facts,
    pub layout_dirty: bool,
    /// `FullEngineState::layout_prep_gen` snapshot when `prepare_island_nodes` last ran on this root.
    pub prepared_gen: u64,
    /// True once this node has completed at least one non-`MEASURE_ONLY` `layout_island` pass.
    pub has_mounted_layout: bool,
    /// True once this node has received at least one non-hidden Taffy layout style (so mount
    /// styles do not trigger spurious layout transitions).
    pub has_layout_styled: bool,
    /// Set during `@container` convergence passes so paint/motion finalize once after convergence.
    pub container_restyled: bool,

    // --- @container ---
    pub container_type: ContainerType,
    pub container_names: Vec<String>,
    pub container_box: Option<(f32, f32)>,
    pub reads_containers: bool,

    // --- Paint wire (CssView only) ---
    pub paint_box_needs: BoxNeeds,
    /// True only when `paint_decls` references `clip-path: margin-box` so margin changes can
    /// invalidate paint geometry without recomputing gradients/shadows on every `margin` tick.
    pub paint_needs_margin: bool,
    pub paint_decls: Box<[Decl]>,
    pub paint_lens: Lens,
    pub paint_list: Vec<(StyleProp, StyleValue)>,
    pub ever_painted_props: Vec<StyleProp>,
    pub paint_bytes: Vec<u8>,
    pub paint_rev: u64,
    pub paint_geom: Option<Geom>,
    pub paint_box_due: bool,
    pub needs_view: bool,
    /// True when visual properties are rendered natively via RN `ViewProps` (empty `paint_bytes`,
    /// no `CssPaint` host allocation).
    pub native_paint: bool,
    /// True when layout is delegated natively to Yoga (not Taffy; `is_taffy_island_root == false`).
    pub yoga_passthrough: bool,
    /// True when `yoga_passthrough` uses CSS `display: block` / `flow-root` column mapping
    /// (`NUC_RN_CSS_VIEW_FLAG_YOGA_BLOCK`) with flex-item suppression on direct children.
    pub yoga_passthrough_block: bool,
    /// Cached result of `can_yoga_passthrough_block_self` so post-children re-checks when only a
    /// direct child changes do not need to re-resolve the parent's declarations.
    pub can_yoga_self_block: bool,
    /// Cached result of `can_yoga_passthrough_block_child_self` (whether this node's own style is
    /// safe as a direct child of a `YogaBlock` container).
    pub block_child_safe: bool,
    /// True when this node could collapse through itself vertically in CSS block layout (empty or
    /// auto/zero height with zero vertical padding/border and visible overflow).
    pub may_collapse_through: bool,
    /// True when a descendant's non-zero top/bottom margin can escape through this node's own
    /// top/bottom border edge (non-BFC block without blocking padding/border/height).
    pub child_top_margin_escapes: bool,
    pub child_bottom_margin_escapes: bool,
    /// True when this node exposes a non-zero top/bottom margin to its parent (either its own
    /// margin or an escaping descendant margin).
    pub escapes_top_margin: bool,
    pub escapes_bottom_margin: bool,
    /// True when this node or a descendant inside an `auto`-height chain declares a `%` height /
    /// `min-height` / `max-height` / vertical relative inset (used to keep `YogaBlock` from
    /// turning an indefinite block height into a definite column-flex height).
    pub subtree_has_pct_height: bool,
    /// True when this node or a descendant inside a non-fixed-px-width chain declares a `%`
    /// horizontal size, margin, padding, or relative inset (guards against two-pass stretch
    /// divergence under column flex / Yoga).
    pub subtree_has_pct_width: bool,
    /// Last committed `is_taffy_island_root` state, used to detect implicit island-root transitions
    /// (e.g. when a parent flips Taffy -> YogaPassthrough) and force patch emission.
    pub was_island_root: bool,

    // --- Inline React Native style overrides & !important cascade masks ---
    pub inline_layout: Option<Box<NucRnInlineLayout>>,
    pub important_layout_mask: u64,
    pub important_visual_mask: u64,

    // --- Motion wire (CssView only) ---
    pub motion: Option<Box<FullNodeMotion>>,
    /// Unacknowledged `(motion_rev, Record)` entries accumulated across `commit()` and
    /// `layout_island()` until `nuc_rn_ack_motion(acked_rev)` prunes entries with `rev <= acked_rev`.
    pub pending_motion_records: Vec<(u64, Record)>,
    pub motion_bytes: Vec<u8>,
    pub motion_rev: u64,
}

impl Default for FullNodeData {
    fn default() -> Self {
        Self {
            layout_style: taffy::LayoutStyle::from_style(css_layout::css_box_base(false)),
            calcs: Vec::new(),
            cache: taffy::Cache::new(),
            layout: taffy::Layout::new(),
            detailed_info: taffy::DetailedLayoutInfo::None,
            hoisted: Vec::new(),
            layout_children: Vec::new(),
            has_custom_layout_children: false,
            facts: Facts {
                order: 0,
                z_index: None,
                contents: false,
                hidden: false,
                contains_oof: false,
                sticky: false,
                declared_overflow: taffy::Point {
                    x: taffy::Overflow::Visible,
                    y: taffy::Overflow::Visible,
                },
            },
            layout_dirty: true,
            prepared_gen: 0,
            has_mounted_layout: false,
            has_layout_styled: false,
            container_restyled: false,
            container_type: ContainerType::Normal,
            container_names: Vec::new(),
            container_box: None,
            reads_containers: false,
            paint_box_needs: BoxNeeds::Nothing,
            paint_needs_margin: false,
            paint_decls: Box::new([]),
            paint_lens: Lens::new(css_values::ROOT_FONT_SIZE, &css_values::Env::default()),
            paint_list: Vec::new(),
            ever_painted_props: Vec::new(),
            paint_bytes: Vec::new(),
            paint_rev: 0,
            paint_geom: None,
            paint_box_due: false,
            needs_view: false,
            native_paint: false,
            yoga_passthrough: false,
            yoga_passthrough_block: false,
            can_yoga_self_block: false,
            block_child_safe: false,
            may_collapse_through: true,
            child_top_margin_escapes: false,
            child_bottom_margin_escapes: false,
            escapes_top_margin: false,
            escapes_bottom_margin: false,
            subtree_has_pct_height: false,
            subtree_has_pct_width: false,
            was_island_root: false,
            inline_layout: None,
            important_layout_mask: 0,
            important_visual_mask: 0,
            motion: None,
            pending_motion_records: Vec::new(),
            motion_bytes: Vec::new(),
            motion_rev: 0,
        }
    }
}

/// Engine-level state for `--features full` (stored directly inside `NucRnEngine`, zero TLS).
pub struct FullEngineState {
    pub calcs: Calcs,
    pub flex_scratch: taffy::FlexScratch,
    /// Shared fallback CSS box `LayoutStyle` (allocated once per engine, zero per-pass cost).
    pub default_style: taffy::LayoutStyle,
    /// Shared empty `DetailedLayoutInfo::None` for `LayoutContainingBlock`.
    pub default_detailed: taffy::DetailedLayoutInfo,
    /// Live node indices with `container_type != ContainerType::Normal`.
    pub containers: Vec<u32>,
    /// Precomputed table of which `@container` conditions in the loaded sheet contain `style()`.
    pub style_conditions: Vec<bool>,
    /// Monotonic animation run ID generator for `CssView` animations.
    pub next_animation_id: u32,
    /// Live `CssView` node indices with pending discrete transition holds.
    pub holding_nodes: Vec<u32>,
    /// Monotonic generation bumped on any tree topology, component kind, `order`, or `contents`
    /// change so steady-state animation ticks skip redundant `prepare_island_nodes` walks.
    pub layout_prep_gen: u64,
    /// `CssView` nodes whose `layout_children` must be rebuilt before layout reads them. Mutations
    /// defer the rebuild here, so inserting K children under one parent rebuilds it once, not K
    /// times; `layout_island` flushes before any read in every mode, and `commit()` flushes at
    /// commit end so apps without Taffy islands do not retain stale entries.
    pending_layout_children: Vec<u32>,
    pending_layout_children_set: FxHashSet<u32>,
    /// Children visited by `layout_children` rebuilds made by flushes (regression tests).
    #[cfg(test)]
    pub layout_children_rebuild_visits: u64,
    /// Counter of post-layout paint finalizations (used by regression tests to verify zero
    /// spurious recomputation during layout-only transitions).
    #[cfg(test)]
    pub paint_recompute_count: u64,
    /// Last non-zero `point_scale` passed to `layout_island` per surface so `layout_motion`
    /// pixel-grid stepping always matches each surface's host display scale even before JS
    /// `setEnvironment` (cleared on `set_environment` scale changes and surface removal).
    pub surface_point_scales: FxHashMap<i32, f32>,
}

impl Default for FullEngineState {
    fn default() -> Self {
        Self::new()
    }
}

impl FullEngineState {
    pub fn new() -> Self {
        Self {
            calcs: Calcs::default(),
            flex_scratch: taffy::FlexScratch::new(),
            default_style: taffy::LayoutStyle::from_style(css_layout::css_box_base(false)),
            default_detailed: taffy::DetailedLayoutInfo::None,
            containers: Vec::new(),
            style_conditions: Vec::new(),
            next_animation_id: 0,
            holding_nodes: Vec::new(),
            layout_prep_gen: 1,
            pending_layout_children: Vec::new(),
            pending_layout_children_set: FxHashSet::default(),
            #[cfg(test)]
            layout_children_rebuild_visits: 0,
            #[cfg(test)]
            paint_recompute_count: 0,
            surface_point_scales: FxHashMap::default(),
        }
    }

    #[inline]
    pub fn set_surface_point_scale(&mut self, surface_id: i32, point_scale: f32) {
        if point_scale.is_finite() && point_scale > 0.0 {
            self.surface_point_scales.insert(surface_id, point_scale);
        }
    }

    #[inline]
    pub fn effective_point_scale(&self, surface_id: i32, env_scale: f32) -> f32 {
        if let Some(&s) = self.surface_point_scales.get(&surface_id)
            && s.is_finite()
            && s > 0.0
        {
            s
        } else {
            env_scale
        }
    }

    /// Schedules a rebuild of `idx`'s `layout_children` for the next `flush_layout_children`.
    #[inline]
    pub fn defer_layout_children(&mut self, idx: u32) {
        if self.pending_layout_children_set.insert(idx) {
            self.pending_layout_children.push(idx);
        }
    }

    /// Rebuilds the `layout_children` of every live node deferred since the last flush.
    pub fn flush_layout_children(&mut self, tree: &mut Tree) {
        if self.pending_layout_children.is_empty() {
            return;
        }
        for idx in self.pending_layout_children.drain(..) {
            if tree.node(idx).flags.has(NodeFlags::ALIVE) {
                rebuild_layout_children(tree, idx);
                #[cfg(test)]
                {
                    self.layout_children_rebuild_visits += tree.node(idx).children.len() as u64;
                }
            }
        }
        self.pending_layout_children_set.clear();
    }

    #[inline]
    pub fn bump_layout_prep_gen(&mut self) {
        self.layout_prep_gen = self.layout_prep_gen.wrapping_add(1).max(1);
    }

    pub fn on_stylesheet_changed(&mut self, sheet: &Sheet) {
        self.style_conditions = sheet
            .stylesheet()
            .containers
            .iter()
            .map(|c| {
                c.queries
                    .iter()
                    .any(|q| css_match::query_reads_style(&q.condition))
            })
            .collect();
    }

    /// Releases any `Calcs` handles and container/holding registrations held by `node` at `idx`.
    pub fn release_node(&mut self, idx: u32, node: &mut RnNode) {
        if let Some(mut full) = node.full.take() {
            if !full.calcs.is_empty() {
                self.calcs.release(std::mem::take(&mut full.calcs));
            }
            if let Some(m) = full.motion.as_deref_mut()
                && !m.layout_calcs.is_empty()
            {
                self.calcs.release(std::mem::take(&mut m.layout_calcs));
            }
            if full.container_type != ContainerType::Normal {
                self.containers.retain(|&c| c != idx);
            }
        }
        self.holding_nodes.retain(|&h| h != idx);
    }

    /// Registers or unregisters `idx` in `self.containers`.
    pub fn sync_container_registration(&mut self, idx: u32, ct: ContainerType) {
        if ct != ContainerType::Normal {
            if !self.containers.contains(&idx) {
                self.containers.push(idx);
            }
        } else {
            self.containers.retain(|&c| c != idx);
        }
    }

    /// Registers or unregisters `idx` in `self.holding_nodes`.
    pub fn sync_holding_registration(&mut self, idx: u32, holds: bool) {
        if holds {
            if !self.holding_nodes.contains(&idx) {
                self.holding_nodes.push(idx);
            }
        } else {
            self.holding_nodes.retain(|&h| h != idx);
        }
    }
}

/// Whether `idx` is inside a Taffy island (either a `CssView` itself or a direct foreign child
/// of a `CssView`).
#[inline]
pub fn needs_full_node_data(tree: &Tree, idx: u32) -> bool {
    let node = tree.node(idx);
    if node.kind == ComponentKind::CssView {
        return true;
    }
    let parent = node.parent;
    parent != NO_NODE && parent != ROOT_IDX && tree.node(parent).kind == ComponentKind::CssView
}

/// Whether resolving `idx` produces Taffy data. Same as `needs_full_node_data`, except for a
/// non-`CssView` child of a `YogaPassthrough` parent that holds no Taffy data yet: Yoga lays that
/// parent out, so the child's Taffy data would go unused. A flip of the parent back to Taffy
/// re-resolves its children, which then get their data. Inline layout still allocates through
/// `set_inline_layout`, and data a node already holds keeps being updated.
#[inline]
pub fn wants_full_resolution(tree: &Tree, idx: u32) -> bool {
    let node = tree.node(idx);
    if node.kind == ComponentKind::CssView {
        return true;
    }
    let parent = node.parent;
    if parent == NO_NODE || parent == ROOT_IDX {
        return false;
    }
    let p = tree.node(parent);
    // Keep `FullNodeData` up-to-date on direct foreign children of `display: block`
    // `YogaPassthrough` containers (as well as Taffy parents) so block child-safety & margin
    // collapsing checks stay exact on initial mount and reactive child updates, while pure flex
    // `YogaPassthrough` cards still skip `FullNodeData` on their `<Text>` children.
    p.kind == ComponentKind::CssView
        && (node.full.is_some()
            || !p
                .full
                .as_deref()
                .is_some_and(|f| f.yoga_passthrough && !f.yoga_passthrough_block))
}

/// Whether `idx` is the root of a Taffy island: a `CssView` that is NOT in `yoga_passthrough`
/// mode and whose parent is not a Taffy-laid-out `CssView`.
#[inline]
pub fn is_taffy_island_root(tree: &Tree, idx: u32) -> bool {
    let node = tree.node(idx);
    if node.kind != ComponentKind::CssView {
        return false;
    }
    if node.full.as_deref().is_some_and(|f| f.yoga_passthrough) {
        return false;
    }
    let parent = node.parent;
    parent == NO_NODE
        || parent == ROOT_IDX
        || tree.node(parent).kind != ComponentKind::CssView
        || tree
            .node(parent)
            .full
            .as_deref()
            .is_some_and(|pf| pf.yoga_passthrough)
}

/// Cached Taffy layout computation for per-commit `CommitCache` hits (valid when `calcs` is empty
/// and the node has no inline layout overrides).
#[derive(Clone, Debug)]
pub(crate) struct CachedFullLayout {
    pub layout_style: taffy::LayoutStyle,
    pub facts: Facts,
    pub can_yoga_self: bool,
    pub can_yoga_self_block: bool,
    pub block_child_safe: bool,
}

/// Returns `true` iff every layout declaration in `decls` is faithfully representable by React
/// Native's Yoga engine (`NucRnStylePatch` + `ViewProps::yogaStyle`) with identical CSS semantics.
fn can_yoga_passthrough_decls(decls: &[Decl]) -> bool {
    for d in decls {
        match d {
            Decl::Display(v) => {
                if !matches!(v, schema::Display::Flex | schema::Display::None) {
                    return false;
                }
            }
            Decl::Position(v) => {
                if matches!(v, schema::Position::Fixed | schema::Position::Sticky) {
                    return false;
                }
            }
            Decl::Order(_)
            | Decl::AspectRatio(_)
            | Decl::GridTemplateColumns(_)
            | Decl::GridTemplateRows(_)
            | Decl::GridColumnStart(_)
            | Decl::GridColumnEnd(_)
            | Decl::GridRowStart(_)
            | Decl::GridRowEnd(_)
            | Decl::GridAutoFlow(_)
            | Decl::GridTemplateAreas(_)
            | Decl::GridAutoRows(_)
            | Decl::GridAutoColumns(_)
            | Decl::JustifyItems(_)
            | Decl::JustifySelf(_)
            | Decl::ContainerType(_)
            | Decl::ContainerName(_) => return false,
            Decl::Overflow(v) | Decl::OverflowY(v) => {
                if matches!(v, schema::Overflow::Clip) {
                    return false;
                }
            }
            Decl::Width(dim)
            | Decl::Height(dim)
            | Decl::MinWidth(dim)
            | Decl::MinHeight(dim)
            | Decl::MaxWidth(dim)
            | Decl::MaxHeight(dim)
            | Decl::FlexBasis(dim)
            | Decl::MarginTop(dim)
            | Decl::MarginRight(dim)
            | Decl::MarginBottom(dim)
            | Decl::MarginLeft(dim)
            | Decl::Top(dim)
            | Decl::Right(dim)
            | Decl::Bottom(dim)
            | Decl::Left(dim) => {
                if dim.is_sizing_keyword() {
                    return false;
                }
            }
            Decl::JustifyContent(v) => {
                if !matches!(
                    v,
                    schema::AlignContent::FlexStart
                        | schema::AlignContent::Start
                        | schema::AlignContent::FlexEnd
                        | schema::AlignContent::End
                        | schema::AlignContent::Center
                        | schema::AlignContent::SpaceBetween
                        | schema::AlignContent::SpaceAround
                        | schema::AlignContent::SpaceEvenly
                ) {
                    return false;
                }
            }
            Decl::AlignItems(v) => {
                if !matches!(
                    v,
                    schema::AlignItems::FlexStart
                        | schema::AlignItems::Start
                        | schema::AlignItems::SelfStart
                        | schema::AlignItems::FlexEnd
                        | schema::AlignItems::End
                        | schema::AlignItems::SelfEnd
                        | schema::AlignItems::Center
                        | schema::AlignItems::Stretch
                        | schema::AlignItems::Normal
                        | schema::AlignItems::Baseline
                ) {
                    return false;
                }
            }
            Decl::AlignSelf(v) => {
                if !matches!(
                    v,
                    schema::AlignSelf::Auto
                        | schema::AlignSelf::FlexStart
                        | schema::AlignSelf::Start
                        | schema::AlignSelf::SelfStart
                        | schema::AlignSelf::FlexEnd
                        | schema::AlignSelf::End
                        | schema::AlignSelf::SelfEnd
                        | schema::AlignSelf::Center
                        | schema::AlignSelf::Stretch
                        | schema::AlignSelf::Normal
                        | schema::AlignSelf::Baseline
                ) {
                    return false;
                }
            }
            Decl::AlignContent(v) => {
                if !matches!(
                    v,
                    schema::AlignContent::FlexStart
                        | schema::AlignContent::Start
                        | schema::AlignContent::FlexEnd
                        | schema::AlignContent::End
                        | schema::AlignContent::Center
                        | schema::AlignContent::Stretch
                        | schema::AlignContent::SpaceBetween
                        | schema::AlignContent::SpaceAround
                        | schema::AlignContent::SpaceEvenly
                ) {
                    return false;
                }
            }
            Decl::Calc(_, c) if c.has_percent() => return false,
            _ => {}
        }
    }
    true
}

/// Checks whether a `CssView`'s own resolved layout can run directly in Yoga without Taffy.
#[allow(clippy::too_many_arguments)]
fn can_yoga_passthrough_self(
    decls: &[Decl],
    layout_style: &taffy::LayoutStyle,
    facts: &Facts,
    calcs_empty: bool,
    box_needs: BoxNeeds,
    container_type: ContainerType,
    reads_containers: bool,
    has_layout_motion: bool,
) -> bool {
    if !calcs_empty
        || container_type != ContainerType::Normal
        || reads_containers
        || has_layout_motion
        || facts.order != 0
        || facts.contents
        || facts.sticky
    {
        return false;
    }
    // Box-dependent paint (gradients, masks, clip-path, percentage/elliptical border-radius)
    // requires post-layout `paint_geom` from `finalize_island_paint_and_motion`.
    match box_needs {
        BoxNeeds::Nothing => {}
        BoxNeeds::Radii => {
            if paint_motion::has_non_native_radius_decl(decls) {
                return false;
            }
        }
        BoxNeeds::All => return false,
    }
    if !matches!(
        layout_style.display(),
        taffy::Display::Flex | taffy::Display::None
    ) {
        return false;
    }
    if taffy::CoreStyle::box_sizing(layout_style) != taffy::BoxSizing::BorderBox {
        return false;
    }
    if facts.declared_overflow.x != facts.declared_overflow.y
        || matches!(facts.declared_overflow.x, taffy::Overflow::Clip)
    {
        return false;
    }
    // CSS `transform`/`filter`/`backdrop-filter`/`contain` establish an OOF containing block
    // even when `position: static`, which Yoga does not model for `PositionType::Static`.
    if facts.contains_oof && taffy::CoreStyle::position(layout_style) == taffy::Position::Static {
        return false;
    }
    can_yoga_passthrough_decls(decls)
}

/// Checks whether a `CssView`'s children can be laid out natively in Yoga without diverging from
/// CSS Flexbox §4.5 automatic minimum size (`min-width`/`min-height: auto`) or multi-item
/// shrinking semantics.
///
/// Only `display: none`, leaf containers (0 children), and single-`<Text>`-child containers
/// (where `NucRnCommitHook` injects CSS flex-item defaults `flex-shrink: 1; position: static` on
/// the `<Text>` child) pass through to Yoga; all multi-child containers remain on Taffy.
fn can_yoga_passthrough_children(tree: &Tree, idx: u32, display: taffy::Display) -> bool {
    if display == taffy::Display::None {
        return true;
    }
    let children = &tree.node(idx).children;
    children.is_empty()
        || (children.len() == 1 && tree.node(children[0]).kind == ComponentKind::Text)
}

#[inline]
fn lp_is_zero(lp: taffy::LengthPercentage) -> bool {
    let raw = lp.into_raw();
    matches!(
        raw.tag(),
        taffy::CompactLength::LENGTH_TAG | taffy::CompactLength::PERCENT_TAG
    ) && raw.value() == 0.0
}

#[inline]
fn lpa_is_zero(lp: taffy::LengthPercentageAuto) -> bool {
    let raw = lp.into_raw();
    matches!(
        raw.tag(),
        taffy::CompactLength::LENGTH_TAG | taffy::CompactLength::PERCENT_TAG
    ) && raw.value() == 0.0
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum VertMarginKind {
    Zero,
    Positive,
    NegativeOrUnsupported,
}

#[inline]
fn vert_margin_kind(lp: taffy::LengthPercentageAuto) -> VertMarginKind {
    let raw = lp.into_raw();
    match raw.tag() {
        taffy::CompactLength::LENGTH_TAG | taffy::CompactLength::PERCENT_TAG => {
            let v = raw.value();
            if v == 0.0 {
                VertMarginKind::Zero
            } else if v > 0.0 && v.is_finite() {
                VertMarginKind::Positive
            } else {
                VertMarginKind::NegativeOrUnsupported
            }
        }
        _ => VertMarginKind::NegativeOrUnsupported,
    }
}

#[inline]
fn padding_and_border_all_zero(style: &taffy::LayoutStyle) -> bool {
    let p = taffy::CoreStyle::padding(style);
    let b = taffy::CoreStyle::border(style);
    lp_is_zero(p.top)
        && lp_is_zero(p.right)
        && lp_is_zero(p.bottom)
        && lp_is_zero(p.left)
        && lp_is_zero(b.top)
        && lp_is_zero(b.right)
        && lp_is_zero(b.bottom)
        && lp_is_zero(b.left)
}

#[inline]
fn has_definite_positive_height(style: &taffy::LayoutStyle) -> bool {
    let h = taffy::CoreStyle::size(style).height.into_raw();
    if h.tag() == taffy::CompactLength::LENGTH_TAG && h.value() > 0.0 {
        return true;
    }
    let mh = taffy::CoreStyle::min_size(style).height.into_raw();
    mh.tag() == taffy::CompactLength::LENGTH_TAG && mh.value() > 0.0
}

fn can_yoga_passthrough_block_decls(decls: &[Decl]) -> bool {
    for d in decls {
        match d {
            Decl::Display(v) => {
                if !matches!(v, schema::Display::Block | schema::Display::FlowRoot) {
                    return false;
                }
            }
            Decl::Position(v) => {
                if matches!(v, schema::Position::Fixed | schema::Position::Sticky) {
                    return false;
                }
            }
            Decl::Order(_)
            | Decl::AspectRatio(_)
            | Decl::GridTemplateColumns(_)
            | Decl::GridTemplateRows(_)
            | Decl::GridColumnStart(_)
            | Decl::GridColumnEnd(_)
            | Decl::GridRowStart(_)
            | Decl::GridRowEnd(_)
            | Decl::GridAutoFlow(_)
            | Decl::GridTemplateAreas(_)
            | Decl::GridAutoRows(_)
            | Decl::GridAutoColumns(_)
            | Decl::JustifyItems(_)
            | Decl::JustifySelf(_)
            | Decl::ContainerType(_)
            | Decl::ContainerName(_) => return false,
            Decl::Overflow(v) | Decl::OverflowY(v) => {
                if matches!(v, schema::Overflow::Clip) {
                    return false;
                }
            }
            Decl::Width(dim)
            | Decl::Height(dim)
            | Decl::MinWidth(dim)
            | Decl::MinHeight(dim)
            | Decl::MaxWidth(dim)
            | Decl::MaxHeight(dim)
            | Decl::FlexBasis(dim)
            | Decl::MarginTop(dim)
            | Decl::MarginRight(dim)
            | Decl::MarginBottom(dim)
            | Decl::MarginLeft(dim)
            | Decl::Top(dim)
            | Decl::Right(dim)
            | Decl::Bottom(dim)
            | Decl::Left(dim) => {
                if dim.is_sizing_keyword() {
                    return false;
                }
            }
            Decl::Calc(_, c) if c.has_percent() => return false,
            _ => {}
        }
    }
    true
}

/// Checks whether a `CssView`'s own resolved `display: block` / `flow-root` container style is
/// eligible for Yoga column passthrough (`NUC_RN_CSS_VIEW_FLAG_YOGA_BLOCK`). Final eligibility
/// also requires `can_yoga_passthrough_block_children` after direct children are resolved.
#[allow(clippy::too_many_arguments)]
pub(crate) fn can_yoga_passthrough_block_self(
    decls: &[Decl],
    layout_style: &taffy::LayoutStyle,
    facts: &Facts,
    calcs_empty: bool,
    box_needs: BoxNeeds,
    container_type: ContainerType,
    reads_containers: bool,
    has_layout_motion: bool,
) -> bool {
    if !calcs_empty
        || container_type != ContainerType::Normal
        || reads_containers
        || has_layout_motion
        || facts.order != 0
        || facts.contents
        || facts.sticky
    {
        return false;
    }
    match box_needs {
        BoxNeeds::Nothing => {}
        BoxNeeds::Radii => {
            if paint_motion::has_non_native_radius_decl(decls) {
                return false;
            }
        }
        BoxNeeds::All => return false,
    }
    if !matches!(
        layout_style.display(),
        taffy::Display::Block | taffy::Display::FlowRoot
    ) {
        return false;
    }
    if taffy::CoreStyle::box_sizing(layout_style) != taffy::BoxSizing::BorderBox {
        return false;
    }
    if facts.declared_overflow.x != facts.declared_overflow.y
        || matches!(facts.declared_overflow.x, taffy::Overflow::Clip)
    {
        return false;
    }
    if facts.contains_oof && taffy::CoreStyle::position(layout_style) == taffy::Position::Static {
        return false;
    }
    if taffy::BlockContainerStyle::align_content(layout_style) != taffy::AlignContent::NORMAL {
        return false;
    }
    if taffy::BlockContainerStyle::text_align(layout_style) != taffy::TextAlign::Auto {
        return false;
    }
    if taffy::BlockContainerStyle::justify_items(layout_style) != taffy::AlignItems::NORMAL {
        return false;
    }
    if taffy::BlockItemStyle::is_table(layout_style) {
        return false;
    }
    if taffy::CoreStyle::contain(layout_style) != taffy::Contain::default() {
        return false;
    }
    can_yoga_passthrough_block_decls(decls)
}

/// Checks whether a node's own style is safe as a direct child of a `YogaBlock` container
/// (where Yoga lays out children in `flex-direction: column; align-items: stretch` with child
/// flex-item properties suppressed to `flexGrow=0, flexShrink=0, flexBasis=auto, alignSelf=auto`).
pub(crate) fn can_yoga_passthrough_block_child_self(
    decls: &[Decl],
    layout_style: &taffy::LayoutStyle,
    facts: &Facts,
    calcs_empty: bool,
) -> bool {
    if facts.order != 0 || facts.contents || facts.sticky {
        return false;
    }
    if layout_style.display() == taffy::Display::None {
        return true;
    }
    if !calcs_empty {
        return false;
    }
    if matches!(
        taffy::CoreStyle::position(layout_style),
        taffy::Position::Absolute
    ) {
        return false;
    }
    if taffy::BlockItemStyle::is_table(layout_style) {
        return false;
    }
    if taffy::CoreStyle::aspect_ratio(layout_style).is_some() {
        return false;
    }
    if let Some(js) = taffy::BlockItemStyle::justify_self(layout_style)
        && !matches!(
            js.keyword,
            taffy::AlignItemsKeyword::Normal | taffy::AlignItemsKeyword::Stretch
        )
    {
        return false;
    }
    if taffy::CoreStyle::box_sizing(layout_style) != taffy::BoxSizing::BorderBox
        && !padding_and_border_all_zero(layout_style)
    {
        return false;
    }
    let margin = taffy::CoreStyle::margin(layout_style);
    if margin.left.is_auto() || margin.right.is_auto() {
        return false;
    }
    if vert_margin_kind(margin.top) == VertMarginKind::NegativeOrUnsupported
        || vert_margin_kind(margin.bottom) == VertMarginKind::NegativeOrUnsupported
    {
        return false;
    }
    for d in decls {
        match d {
            Decl::Position(schema::Position::Fixed | schema::Position::Sticky) => return false,
            Decl::Width(dim)
            | Decl::Height(dim)
            | Decl::MinWidth(dim)
            | Decl::MinHeight(dim)
            | Decl::MaxWidth(dim)
            | Decl::MaxHeight(dim)
            | Decl::FlexBasis(dim)
            | Decl::MarginTop(dim)
            | Decl::MarginRight(dim)
            | Decl::MarginBottom(dim)
            | Decl::MarginLeft(dim)
            | Decl::Top(dim)
            | Decl::Right(dim)
            | Decl::Bottom(dim)
            | Decl::Left(dim) => {
                if dim.is_sizing_keyword() {
                    return false;
                }
            }
            Decl::Calc(_, c) if c.has_percent() => return false,
            _ => {}
        }
    }
    true
}

/// Updates cached vertical margin-collapse escape flags on `idx` in post-order (after direct
/// children have updated theirs) so arbitrary nested `display: block` trees detect escaping
/// margins in O(direct children).
pub(crate) fn update_margin_escape_flags(tree: &mut Tree, idx: u32) {
    let (
        is_css_view,
        display,
        overflow,
        position,
        align_content,
        is_table,
        padding,
        border,
        margin,
        size,
        min_size_pos,
        kids_snapshot,
    ) = {
        let node = tree.node(idx);
        let Some(full) = node.full.as_deref() else {
            return;
        };
        let style = &full.layout_style;
        (
            node.kind == ComponentKind::CssView,
            style.display(),
            taffy::CoreStyle::overflow(style),
            taffy::CoreStyle::position(style),
            taffy::BlockContainerStyle::align_content(style),
            taffy::BlockItemStyle::is_table(style),
            taffy::CoreStyle::padding(style),
            taffy::CoreStyle::border(style),
            taffy::CoreStyle::margin(style),
            taffy::CoreStyle::size(style),
            has_definite_positive_height(style),
            node.children.clone(),
        )
    };

    let establishes_bfc = !is_css_view
        || display != taffy::Display::Block
        || overflow.x != taffy::Overflow::Visible
        || overflow.y != taffy::Overflow::Visible
        || position.is_out_of_flow()
        || align_content != taffy::AlignContent::NORMAL
        || is_table;

    let may_collapse_through = display == taffy::Display::Block
        && overflow.x == taffy::Overflow::Visible
        && overflow.y == taffy::Overflow::Visible
        && !position.is_out_of_flow()
        && align_content == taffy::AlignContent::NORMAL
        && !is_table
        && lp_is_zero(padding.top)
        && lp_is_zero(padding.bottom)
        && lp_is_zero(border.top)
        && lp_is_zero(border.bottom)
        && !min_size_pos;

    let mut child_top_escapes = false;
    let mut child_bottom_escapes = false;
    if !establishes_bfc {
        let top_blocked = !lp_is_zero(padding.top) || !lp_is_zero(border.top);
        if !top_blocked {
            for &c in &kids_snapshot {
                let Some(cf) = tree.node(c).full.as_deref() else {
                    child_top_escapes = true;
                    break;
                };
                if cf.layout_style.display() == taffy::Display::None
                    || taffy::CoreStyle::position(&cf.layout_style).is_out_of_flow()
                {
                    continue;
                }
                if cf.escapes_top_margin {
                    child_top_escapes = true;
                    break;
                }
                if !cf.may_collapse_through {
                    break;
                }
                if cf.escapes_bottom_margin {
                    child_top_escapes = true;
                    break;
                }
            }
        }
        let bottom_blocked =
            !lp_is_zero(padding.bottom) || !lp_is_zero(border.bottom) || !size.height.is_auto();
        if !bottom_blocked {
            for &c in kids_snapshot.iter().rev() {
                let Some(cf) = tree.node(c).full.as_deref() else {
                    child_bottom_escapes = true;
                    break;
                };
                if cf.layout_style.display() == taffy::Display::None
                    || taffy::CoreStyle::position(&cf.layout_style).is_out_of_flow()
                {
                    continue;
                }
                if cf.escapes_bottom_margin {
                    child_bottom_escapes = true;
                    break;
                }
                if !cf.may_collapse_through {
                    break;
                }
                if cf.escapes_top_margin {
                    child_bottom_escapes = true;
                    break;
                }
            }
        }
    }

    let (own_pct_height, own_pct_width) = {
        let node = tree.node(idx);
        node.full.as_deref().map_or((false, false), |f| {
            let s = &f.layout_style;
            let not_static = taffy::CoreStyle::position(s) != taffy::Position::Static;
            let inset = taffy::CoreStyle::inset(s);
            let pos_pct_vert =
                not_static && (lpa_is_percent(inset.top) || lpa_is_percent(inset.bottom));
            let pos_pct_horiz =
                not_static && (lpa_is_percent(inset.left) || lpa_is_percent(inset.right));
            let sz = taffy::CoreStyle::size(s);
            let min_sz = taffy::CoreStyle::min_size(s);
            let max_sz = taffy::CoreStyle::max_size(s);
            let m = taffy::CoreStyle::margin(s);
            let p = taffy::CoreStyle::padding(s);
            let pct_h = dim_is_percent(sz.height)
                || lpa_is_percent(min_sz.height)
                || lpa_is_percent(max_sz.height)
                || pos_pct_vert;
            let pct_w = dim_is_percent(sz.width)
                || lpa_is_percent(min_sz.width)
                || lpa_is_percent(max_sz.width)
                || lpa_is_percent(m.left)
                || lpa_is_percent(m.right)
                || lp_is_percent(p.left)
                || lp_is_percent(p.right)
                || pos_pct_horiz;
            (pct_h, pct_w)
        })
    };
    let has_fixed_px_height =
        size.height.into_raw().tag() == taffy::CompactLength::LENGTH_TAG;
    let has_fixed_px_width =
        size.width.into_raw().tag() == taffy::CompactLength::LENGTH_TAG;
    let subtree_has_pct_height = own_pct_height
        || (!has_fixed_px_height
            && kids_snapshot.iter().any(|&c| {
                let cn = tree.node(c);
                match cn.full.as_deref() {
                    Some(cf) => cf.subtree_has_pct_height,
                    None => node_resolved_has_pct_height(cn),
                }
            }));
    let subtree_has_pct_width = own_pct_width
        || (!has_fixed_px_width
            && kids_snapshot.iter().any(|&c| {
                let cn = tree.node(c);
                match cn.full.as_deref() {
                    Some(cf) => cf.subtree_has_pct_width,
                    None => node_resolved_has_pct_width(cn),
                }
            }));

    if let Some(full) = tree.node_mut(idx).full.as_deref_mut() {
        full.may_collapse_through = may_collapse_through;
        full.child_top_margin_escapes = child_top_escapes;
        full.child_bottom_margin_escapes = child_bottom_escapes;
        full.escapes_top_margin = !lpa_is_zero(margin.top) || child_top_escapes;
        full.escapes_bottom_margin = !lpa_is_zero(margin.bottom) || child_bottom_escapes;
        full.subtree_has_pct_height = subtree_has_pct_height;
        full.subtree_has_pct_width = subtree_has_pct_width;
    }
}

#[inline]
fn lp_is_percent(d: taffy::LengthPercentage) -> bool {
    d.into_raw().tag() == taffy::CompactLength::PERCENT_TAG
}

#[inline]
fn dim_is_percent(d: taffy::Dimension) -> bool {
    d.into_raw().tag() == taffy::CompactLength::PERCENT_TAG
}

#[inline]
fn lpa_is_percent(d: taffy::LengthPercentageAuto) -> bool {
    d.into_raw().tag() == taffy::CompactLength::PERCENT_TAG
}

/// Checks whether a node that skipped `FullNodeData` allocation (e.g. a non-`CssView` leaf under
/// a flex `YogaPassthrough` `CssView`) carries a CSS percentage height or vertical relative inset
/// in its resolved patch. Nodes with neither `FullNodeData` nor `ResolvedStyle` (such as
/// unstyled RN internal wrappers inside `<ScrollView>`) return `false` so foreign leaves remain
/// eligible for `YogaBlock`.
#[inline]
fn node_resolved_has_pct_height(node: &crate::node::RnNode) -> bool {
    let Some(resolved) = node.resolved.as_deref() else {
        return false;
    };
    let p = &resolved.patch;
    let mask = p.present_layout_mask;
    let pct = crate::patch::NUC_RN_DIM_PERCENT;
    if ((mask & crate::patch::NUC_RN_LAYOUT_HEIGHT) != 0 && p.height.unit == pct)
        || ((mask & crate::patch::NUC_RN_LAYOUT_MIN_HEIGHT) != 0 && p.min_height.unit == pct)
        || ((mask & crate::patch::NUC_RN_LAYOUT_MAX_HEIGHT) != 0 && p.max_height.unit == pct)
    {
        return true;
    }
    let is_static = (mask & crate::patch::NUC_RN_LAYOUT_POSITION) != 0
        && p.position == crate::patch::NUC_RN_POSITION_STATIC;
    !is_static
        && (((mask & crate::patch::NUC_RN_LAYOUT_TOP) != 0 && p.top.unit == pct)
            || ((mask & crate::patch::NUC_RN_LAYOUT_BOTTOM) != 0 && p.bottom.unit == pct))
}

#[inline]
fn node_resolved_has_pct_width(node: &crate::node::RnNode) -> bool {
    let Some(resolved) = node.resolved.as_deref() else {
        return false;
    };
    let p = &resolved.patch;
    let mask = p.present_layout_mask;
    let pct = crate::patch::NUC_RN_DIM_PERCENT;
    if ((mask & crate::patch::NUC_RN_LAYOUT_WIDTH) != 0 && p.width.unit == pct)
        || ((mask & crate::patch::NUC_RN_LAYOUT_MIN_WIDTH) != 0 && p.min_width.unit == pct)
        || ((mask & crate::patch::NUC_RN_LAYOUT_MAX_WIDTH) != 0 && p.max_width.unit == pct)
        || ((mask & crate::patch::NUC_RN_LAYOUT_MARGIN_LEFT) != 0 && p.margin_left.unit == pct)
        || ((mask & crate::patch::NUC_RN_LAYOUT_MARGIN_RIGHT) != 0 && p.margin_right.unit == pct)
        || ((mask & crate::patch::NUC_RN_LAYOUT_PADDING_LEFT) != 0 && p.padding_left.unit == pct)
        || ((mask & crate::patch::NUC_RN_LAYOUT_PADDING_RIGHT) != 0 && p.padding_right.unit == pct)
    {
        return true;
    }
    let is_static = (mask & crate::patch::NUC_RN_LAYOUT_POSITION) != 0
        && p.position == crate::patch::NUC_RN_POSITION_STATIC;
    !is_static
        && (((mask & crate::patch::NUC_RN_LAYOUT_LEFT) != 0 && p.left.unit == pct)
            || ((mask & crate::patch::NUC_RN_LAYOUT_RIGHT) != 0 && p.right.unit == pct))
}

/// Checks whether a `display: block` / `flow-root` container's direct children can be laid out
/// natively by Yoga column (`align-items: stretch`, child flex-item properties suppressed) with
/// pixel-identical semantics to CSS `compute_block_layout`.
pub(crate) fn can_yoga_passthrough_block_children(tree: &Tree, idx: u32) -> bool {
    let parent_node = tree.node(idx);
    let Some(pf) = parent_node.full.as_deref() else {
        return false;
    };
    let pstyle = &pf.layout_style;
    let p_display = pstyle.display();
    let p_overflow = taffy::CoreStyle::overflow(pstyle);
    let p_pad = taffy::CoreStyle::padding(pstyle);
    let p_bdr = taffy::CoreStyle::border(pstyle);
    let p_size = taffy::CoreStyle::size(pstyle);

    let parent_establishes_bfc = p_display == taffy::Display::FlowRoot
        || p_overflow.x != taffy::Overflow::Visible
        || p_overflow.y != taffy::Overflow::Visible;
    let grand = parent_node.parent;
    let grand_is_block_css_view = grand != NO_NODE
        && grand != ROOT_IDX
        && tree.node(grand).kind == ComponentKind::CssView
        && tree
            .node(grand)
            .full
            .as_deref()
            .is_some_and(|gf| gf.layout_style.display() == taffy::Display::Block);
    let parent_is_bfc_outer = parent_establishes_bfc || !grand_is_block_css_view;

    let parent_top_blocked =
        parent_is_bfc_outer || !lp_is_zero(p_pad.top) || !lp_is_zero(p_bdr.top);
    let parent_bottom_blocked = parent_is_bfc_outer
        || !lp_is_zero(p_pad.bottom)
        || !lp_is_zero(p_bdr.bottom)
        || !p_size.height.is_auto();

    let mut prev_has_bottom_margin = false;
    let mut seen_solid_child = false;

    for &c in &parent_node.children {
        let child = tree.node(c);
        let Some(cf) = child.full.as_deref() else {
            return false;
        };
        if !cf.block_child_safe {
            return false;
        }
        if cf.layout_style.display() == taffy::Display::None {
            continue;
        }
        // In CSS block layout, percentage heights inside an `auto`-height chain resolve as
        // indefinite (`auto`), whereas column flexbox / Yoga turns a child's main-axis size into
        // a definite height for its descendants.
        let child_has_fixed_px_height = taffy::CoreStyle::size(&cf.layout_style)
            .height
            .into_raw()
            .tag()
            == taffy::CompactLength::LENGTH_TAG;
        if cf.subtree_has_pct_height && (p_size.height.is_auto() || !child_has_fixed_px_height) {
            return false;
        }
        // If a non-BFC `display: block` child exposes a descendant's margin through its own top
        // or bottom border edge, keeping `idx` in Yoga while the child is a separate BFC/Taffy
        // island would prevent the descendant margin from collapsing onto the child's outer box.
        if cf.child_top_margin_escapes || cf.child_bottom_margin_escapes {
            return false;
        }
        let cm = taffy::CoreStyle::margin(&cf.layout_style);
        let parent_has_fixed_px_width =
            p_size.width.into_raw().tag() == taffy::CompactLength::LENGTH_TAG;
        let parent_has_fixed_px_height =
            p_size.height.into_raw().tag() == taffy::CompactLength::LENGTH_TAG;
        // Relative percentage insets: Yoga resolves `position: relative; top/bottom: N%` against
        // the container's final resolved height even when `height: auto`, whereas CSS / Taffy
        // block layout resolves percentage vertical insets against an indefinite height as `0`.
        // Guard horizontal percentage insets similarly when container width is not fixed px.
        if taffy::CoreStyle::position(&cf.layout_style) != taffy::Position::Static {
            let c_inset = taffy::CoreStyle::inset(&cf.layout_style);
            if !parent_has_fixed_px_height
                && (lpa_is_percent(c_inset.top) || lpa_is_percent(c_inset.bottom))
            {
                return false;
            }
            if !parent_has_fixed_px_width
                && (lpa_is_percent(c_inset.left) || lpa_is_percent(c_inset.right))
            {
                return false;
            }
        }
        // Percentage horizontal sizing/margins/padding/insets inside a non-fixed-px (`auto` or `%`)
        // width chain can resolve differently during intrinsic/two-pass stretch sizing in CSS
        // block vs column flexbox/Yoga (especially under a `flex-direction: row` or shrink-to-fit
        // ancestor, or when an `auto`-width child wraps percentage-width descendants).
        let child_has_fixed_px_width = taffy::CoreStyle::size(&cf.layout_style)
            .width
            .into_raw()
            .tag()
            == taffy::CompactLength::LENGTH_TAG;
        if cf.subtree_has_pct_width && (!parent_has_fixed_px_width || !child_has_fixed_px_width) {
            return false;
        }
        let mt_nonzero = !lpa_is_zero(cm.top);
        let mb_nonzero = !lpa_is_zero(cm.bottom);

        // Parent top margin collapsing with first child (or through leading empty children).
        if !seen_solid_child
            && !parent_top_blocked
            && (mt_nonzero || (cf.may_collapse_through && mb_nonzero))
        {
            return false;
        }
        // Adjacent sibling margin collapsing (including across self-collapsing empty children).
        if prev_has_bottom_margin && (mt_nonzero || (cf.may_collapse_through && mb_nonzero)) {
            return false;
        }
        // Self-collapsing child with both top and bottom margins collapses them into max(mt, mb).
        if cf.may_collapse_through && mt_nonzero && mb_nonzero {
            return false;
        }

        if cf.may_collapse_through {
            prev_has_bottom_margin = prev_has_bottom_margin || mt_nonzero || mb_nonzero;
        } else {
            seen_solid_child = true;
            prev_has_bottom_margin = mb_nonzero;
        }
    }

    // Parent bottom margin collapsing with last child (or through trailing empty children).
    parent_bottom_blocked || !prev_has_bottom_margin
}

/// Clears Taffy caches and sets `layout_dirty = true` on `idx`, all its descendants (so leaves
/// whose changes were skipped during a `YogaPassthrough` period never reuse stale Taffy caches on
/// a `YogaPassthrough -> Taffy` flip), and its ancestors up through any enclosing Taffy island(s).
pub fn invalidate_layout_subtree(tree: &mut Tree, idx: u32) {
    let mut stack = vec![idx];
    let mut visited = 0usize;
    let limit = tree.nodes.len();
    while let Some(cur) = stack.pop() {
        if cur == NO_NODE || cur == ROOT_IDX || visited > limit {
            continue;
        }
        visited += 1;
        let kids = {
            let node = tree.node_mut(cur);
            if let Some(full) = node.full.as_deref_mut() {
                full.cache.clear();
                full.layout_dirty = true;
            }
            node.children.clone()
        };
        for c in kids {
            stack.push(c);
        }
    }
    invalidate_layout_up(tree, idx);
}

/// Clears Taffy caches and sets `layout_dirty = true` on `idx` and its ancestors up through any
/// enclosing Taffy island(s), crossing direct foreign parents that participate in an outer island
/// (e.g. `CssView A -> LiquidGlass B -> CssView C`).
pub fn invalidate_layout_up(tree: &mut Tree, idx: u32) {
    let mut cur = idx;
    let mut steps = 0usize;
    let limit = tree.nodes.len();
    while cur != NO_NODE && cur != ROOT_IDX && steps <= limit {
        let node = tree.node_mut(cur);
        if let Some(full) = node.full.as_deref_mut() {
            full.cache.clear();
            full.layout_dirty = true;
        }
        let parent = node.parent;
        if parent == NO_NODE || parent == ROOT_IDX {
            break;
        }
        let pnode = tree.node(parent);
        if pnode.kind != ComponentKind::CssView && pnode.full.is_none() {
            break;
        }
        cur = parent;
        steps += 1;
    }
}

/// Returns true iff any declaration references `clip-path: margin-box`, the only `css-paint`
/// feature that reads `Geom::margin`.
fn decls_need_margin(decls: &[Decl]) -> bool {
    decls.iter().any(|d| {
        matches!(
            d,
            Decl::ClipPath(Some(c)) if c.reference == schema::GeometryBox::MarginBox
        )
    })
}

/// Rebuilds the cached `layout_children` of a `CssView` node if any direct child has non-zero
/// CSS `order` or is a `display: contents` `CssView`. When neither applies, marks
/// `has_custom_layout_children = false` so layout reads `node.children` directly with zero copy.
pub fn rebuild_layout_children(tree: &mut Tree, idx: u32) {
    if tree.node(idx).kind != ComponentKind::CssView {
        return;
    }
    let child_len = tree.node(idx).children.len();
    let mut needs_custom = false;
    for i in 0..child_len {
        let c = tree.node(idx).children[i];
        let cn = tree.node(c);
        if cn.full.as_deref().is_some_and(|f| {
            f.facts.order != 0 || (cn.kind == ComponentKind::CssView && f.facts.contents)
        }) {
            needs_custom = true;
            break;
        }
    }
    if !needs_custom {
        if let Some(full) = tree.node_mut(idx).full.as_deref_mut() {
            full.has_custom_layout_children = false;
            full.layout_children.clear();
        }
        return;
    }

    fn collect_flat(tree: &Tree, parent: u32, out: &mut Vec<u32>, depth: usize) {
        if depth > 64 {
            return;
        }
        for &c in &tree.node(parent).children {
            let cn = tree.node(c);
            let is_contents = cn.kind == ComponentKind::CssView
                && cn.full.as_deref().is_some_and(|f| f.facts.contents);
            if is_contents {
                collect_flat(tree, c, out, depth + 1);
            } else {
                out.push(c);
            }
        }
    }

    let mut flat = Vec::with_capacity(child_len);
    collect_flat(tree, idx, &mut flat, 0);
    css_layout::sort_by_order(&mut flat, |c| {
        tree.node(c).full.as_deref().map_or(0, |f| f.facts.order)
    });
    if let Some(full) = tree.node_mut(idx).full.as_deref_mut() {
        full.layout_children = flat;
        full.has_custom_layout_children = true;
    }
}

fn inline_dim(d: NucRnDim) -> Option<schema::Dimension> {
    match d.unit {
        NUC_RN_DIM_AUTO => Some(schema::Dimension::Auto),
        NUC_RN_DIM_PT if d.value.is_finite() => Some(schema::Dimension::Length(schema::Length::px(d.value))),
        NUC_RN_DIM_PERCENT if d.value.is_finite() => Some(schema::Dimension::Percent(d.value)),
        _ => None,
    }
}

fn inline_lp(d: NucRnDim) -> Option<schema::LengthPercentage> {
    match d.unit {
        NUC_RN_DIM_PT if d.value.is_finite() => {
            Some(schema::LengthPercentage::Length(schema::Length::px(d.value)))
        }
        NUC_RN_DIM_PERCENT if d.value.is_finite() => Some(schema::LengthPercentage::Percent(d.value)),
        _ => None,
    }
}

fn append_inline_layout_decls(
    base_decls: &[Decl],
    inline: &NucRnInlineLayout,
    imp_layout_mask: u64,
    out: &mut Vec<Decl>,
) {
    let eff = inline.layout_mask & !imp_layout_mask;
    if eff == 0 {
        return;
    }

    // Use the same effective gaps for display inference and layout. An explicit zero
    // keeps the RN flex axis stable when the spacing changes.
    let gap = |bit: u64, dim| (eff & bit != 0).then_some(dim).and_then(inline_lp);
    let row_gap = gap(NUC_RN_LAYOUT_ROW_GAP, inline.row_gap);
    let column_gap = gap(NUC_RN_LAYOUT_COLUMN_GAP, inline.column_gap);

    // RN View defaults to flex column. Keep explicit display and direction declarations.
    const FLEX_CONTAINER_BITS: u64 = NUC_RN_LAYOUT_FLEX_DIRECTION
        | NUC_RN_LAYOUT_FLEX_WRAP
        | NUC_RN_LAYOUT_JUSTIFY_CONTENT
        | NUC_RN_LAYOUT_ALIGN_ITEMS
        | NUC_RN_LAYOUT_ALIGN_CONTENT;
    if (eff & NUC_RN_LAYOUT_DISPLAY) == 0
        && (imp_layout_mask & NUC_RN_LAYOUT_DISPLAY) == 0
        && (eff & FLEX_CONTAINER_BITS != 0 || row_gap.is_some() || column_gap.is_some())
        && !base_decls.iter().any(|d| matches!(d, Decl::Display(_)))
    {
        out.push(Decl::Display(schema::Display::Flex));
        if (eff & NUC_RN_LAYOUT_FLEX_DIRECTION) == 0
            && !base_decls
                .iter()
                .any(|d| matches!(d, Decl::FlexDirection(_)))
        {
            out.push(Decl::FlexDirection(schema::FlexDirection::Column));
        }
    }

    if (eff & NUC_RN_LAYOUT_DISPLAY) != 0 {
        let v = match inline.display {
            NUC_RN_DISPLAY_NONE => schema::Display::None,
            NUC_RN_DISPLAY_CONTENTS => schema::Display::Contents,
            _ => schema::Display::Flex,
        };
        out.push(Decl::Display(v));
    }
    if (eff & NUC_RN_LAYOUT_POSITION) != 0 {
        let v = match inline.position {
            NUC_RN_POSITION_STATIC => schema::Position::Static,
            NUC_RN_POSITION_ABSOLUTE => schema::Position::Absolute,
            _ => schema::Position::Relative,
        };
        out.push(Decl::Position(v));
    }
    if (eff & NUC_RN_LAYOUT_FLEX_DIRECTION) != 0 {
        let v = match inline.flex_direction {
            NUC_RN_FLEX_DIR_ROW => schema::FlexDirection::Row,
            NUC_RN_FLEX_DIR_ROW_REVERSE => schema::FlexDirection::RowReverse,
            NUC_RN_FLEX_DIR_COLUMN_REVERSE => schema::FlexDirection::ColumnReverse,
            _ => schema::FlexDirection::Column,
        };
        out.push(Decl::FlexDirection(v));
    }
    if (eff & NUC_RN_LAYOUT_FLEX_WRAP) != 0 {
        let v = match inline.flex_wrap {
            NUC_RN_FLEX_WRAP_WRAP => schema::FlexWrap::Wrap,
            NUC_RN_FLEX_WRAP_WRAP_REVERSE => schema::FlexWrap::WrapReverse,
            _ => schema::FlexWrap::NoWrap,
        };
        out.push(Decl::FlexWrap(v));
    }
    if (eff & NUC_RN_LAYOUT_JUSTIFY_CONTENT) != 0 {
        let v = match inline.justify_content {
            NUC_RN_JUSTIFY_FLEX_END => schema::AlignContent::FlexEnd,
            NUC_RN_JUSTIFY_CENTER => schema::AlignContent::Center,
            NUC_RN_JUSTIFY_SPACE_BETWEEN => schema::AlignContent::SpaceBetween,
            NUC_RN_JUSTIFY_SPACE_AROUND => schema::AlignContent::SpaceAround,
            NUC_RN_JUSTIFY_SPACE_EVENLY => schema::AlignContent::SpaceEvenly,
            _ => schema::AlignContent::FlexStart,
        };
        out.push(Decl::JustifyContent(v));
    }
    if (eff & NUC_RN_LAYOUT_ALIGN_ITEMS) != 0 {
        let v = match inline.align_items {
            NUC_RN_ALIGN_ITEMS_FLEX_START => schema::AlignItems::FlexStart,
            NUC_RN_ALIGN_ITEMS_FLEX_END => schema::AlignItems::FlexEnd,
            NUC_RN_ALIGN_ITEMS_CENTER => schema::AlignItems::Center,
            NUC_RN_ALIGN_ITEMS_BASELINE => schema::AlignItems::Baseline,
            _ => schema::AlignItems::Stretch,
        };
        out.push(Decl::AlignItems(v));
    }
    if (eff & NUC_RN_LAYOUT_ALIGN_SELF) != 0 {
        let v = match inline.align_self {
            NUC_RN_ALIGN_SELF_FLEX_START => schema::AlignSelf::FlexStart,
            NUC_RN_ALIGN_SELF_FLEX_END => schema::AlignSelf::FlexEnd,
            NUC_RN_ALIGN_SELF_CENTER => schema::AlignSelf::Center,
            NUC_RN_ALIGN_SELF_STRETCH => schema::AlignSelf::Stretch,
            NUC_RN_ALIGN_SELF_BASELINE => schema::AlignSelf::Baseline,
            _ => schema::AlignSelf::Auto,
        };
        out.push(Decl::AlignSelf(v));
    }
    if (eff & NUC_RN_LAYOUT_ALIGN_CONTENT) != 0 {
        let v = match inline.align_content {
            NUC_RN_ALIGN_CONTENT_FLEX_END => schema::AlignContent::FlexEnd,
            NUC_RN_ALIGN_CONTENT_CENTER => schema::AlignContent::Center,
            NUC_RN_ALIGN_CONTENT_STRETCH => schema::AlignContent::Stretch,
            NUC_RN_ALIGN_CONTENT_SPACE_BETWEEN => schema::AlignContent::SpaceBetween,
            NUC_RN_ALIGN_CONTENT_SPACE_AROUND => schema::AlignContent::SpaceAround,
            NUC_RN_ALIGN_CONTENT_SPACE_EVENLY => schema::AlignContent::SpaceEvenly,
            _ => schema::AlignContent::FlexStart,
        };
        out.push(Decl::AlignContent(v));
    }
    if (eff & NUC_RN_LAYOUT_FLEX_GROW) != 0 && inline.flex_grow.is_finite() {
        out.push(Decl::FlexGrow(inline.flex_grow));
    }
    if (eff & NUC_RN_LAYOUT_FLEX_SHRINK) != 0 && inline.flex_shrink.is_finite() {
        out.push(Decl::FlexShrink(inline.flex_shrink));
    }
    if (eff & NUC_RN_LAYOUT_FLEX_BASIS) != 0
        && let Some(d) = inline_dim(inline.flex_basis)
    {
        out.push(Decl::FlexBasis(d));
    }
    if let Some(lp) = row_gap {
        out.push(Decl::RowGap(lp));
    }
    if let Some(lp) = column_gap {
        out.push(Decl::ColumnGap(lp));
    }
    if (eff & NUC_RN_LAYOUT_WIDTH) != 0
        && let Some(d) = inline_dim(inline.width)
    {
        out.push(Decl::Width(d));
    }
    if (eff & NUC_RN_LAYOUT_HEIGHT) != 0
        && let Some(d) = inline_dim(inline.height)
    {
        out.push(Decl::Height(d));
    }
    if (eff & NUC_RN_LAYOUT_MIN_WIDTH) != 0
        && let Some(d) = inline_dim(inline.min_width)
    {
        out.push(Decl::MinWidth(d));
    }
    if (eff & NUC_RN_LAYOUT_MIN_HEIGHT) != 0
        && let Some(d) = inline_dim(inline.min_height)
    {
        out.push(Decl::MinHeight(d));
    }
    if (eff & NUC_RN_LAYOUT_MAX_WIDTH) != 0
        && let Some(d) = inline_dim(inline.max_width)
    {
        out.push(Decl::MaxWidth(d));
    }
    if (eff & NUC_RN_LAYOUT_MAX_HEIGHT) != 0
        && let Some(d) = inline_dim(inline.max_height)
    {
        out.push(Decl::MaxHeight(d));
    }
    if (eff & NUC_RN_LAYOUT_ASPECT_RATIO) != 0
        && inline.aspect_ratio.is_finite()
        && inline.aspect_ratio > 0.0
    {
        out.push(Decl::AspectRatio(inline.aspect_ratio));
    }
    if (eff & NUC_RN_LAYOUT_PADDING_TOP) != 0
        && let Some(lp) = inline_lp(inline.padding_top)
    {
        out.push(Decl::PaddingTop(lp));
    }
    if (eff & NUC_RN_LAYOUT_PADDING_RIGHT) != 0
        && let Some(lp) = inline_lp(inline.padding_right)
    {
        out.push(Decl::PaddingRight(lp));
    }
    if (eff & NUC_RN_LAYOUT_PADDING_BOTTOM) != 0
        && let Some(lp) = inline_lp(inline.padding_bottom)
    {
        out.push(Decl::PaddingBottom(lp));
    }
    if (eff & NUC_RN_LAYOUT_PADDING_LEFT) != 0
        && let Some(lp) = inline_lp(inline.padding_left)
    {
        out.push(Decl::PaddingLeft(lp));
    }
    if (eff & NUC_RN_LAYOUT_MARGIN_TOP) != 0
        && let Some(d) = inline_dim(inline.margin_top)
    {
        out.push(Decl::MarginTop(d));
    }
    if (eff & NUC_RN_LAYOUT_MARGIN_RIGHT) != 0
        && let Some(d) = inline_dim(inline.margin_right)
    {
        out.push(Decl::MarginRight(d));
    }
    if (eff & NUC_RN_LAYOUT_MARGIN_BOTTOM) != 0
        && let Some(d) = inline_dim(inline.margin_bottom)
    {
        out.push(Decl::MarginBottom(d));
    }
    if (eff & NUC_RN_LAYOUT_MARGIN_LEFT) != 0
        && let Some(d) = inline_dim(inline.margin_left)
    {
        out.push(Decl::MarginLeft(d));
    }
    if (eff & NUC_RN_LAYOUT_TOP) != 0
        && let Some(d) = inline_dim(inline.top)
    {
        out.push(Decl::Top(d));
    }
    if (eff & NUC_RN_LAYOUT_RIGHT) != 0
        && let Some(d) = inline_dim(inline.right)
    {
        out.push(Decl::Right(d));
    }
    if (eff & NUC_RN_LAYOUT_BOTTOM) != 0
        && let Some(d) = inline_dim(inline.bottom)
    {
        out.push(Decl::Bottom(d));
    }
    if (eff & NUC_RN_LAYOUT_LEFT) != 0
        && let Some(d) = inline_dim(inline.left)
    {
        out.push(Decl::Left(d));
    }
    if (eff & NUC_RN_LAYOUT_OVERFLOW) != 0 {
        let v = match inline.overflow {
            NUC_RN_OVERFLOW_HIDDEN => schema::Overflow::Hidden,
            NUC_RN_OVERFLOW_SCROLL => schema::Overflow::Scroll,
            _ => schema::Overflow::Visible,
        };
        out.push(Decl::Overflow(v));
        out.push(Decl::OverflowY(v));
    }
    if (eff & NUC_RN_LAYOUT_DIRECTION) != 0 {
        match inline.direction {
            NUC_RN_DIRECTION_LTR => out.push(Decl::Direction(schema::Direction::Ltr)),
            NUC_RN_DIRECTION_RTL => out.push(Decl::Direction(schema::Direction::Rtl)),
            _ => {}
        }
    }
    if (eff & NUC_RN_LAYOUT_Z_INDEX) != 0 {
        out.push(Decl::ZIndex(Some(inline.z_index)));
    }
    if (eff & NUC_RN_LAYOUT_BOX_SIZING) != 0 {
        let v = match inline.box_sizing {
            NUC_RN_BOX_SIZING_CONTENT_BOX => schema::BoxSizing::ContentBox,
            _ => schema::BoxSizing::BorderBox,
        };
        out.push(Decl::BoxSizing(v));
    }
    if (eff & NUC_RN_LAYOUT_BORDER_TOP_WIDTH) != 0 && inline.border_top_width.is_finite() {
        out.push(Decl::BorderTopStyle(schema::LineStyle::Solid));
        out.push(Decl::BorderTopWidth(schema::Length::px(
            inline.border_top_width.max(0.0),
        )));
    }
    if (eff & NUC_RN_LAYOUT_BORDER_RIGHT_WIDTH) != 0 && inline.border_right_width.is_finite() {
        out.push(Decl::BorderRightStyle(schema::LineStyle::Solid));
        out.push(Decl::BorderRightWidth(schema::Length::px(
            inline.border_right_width.max(0.0),
        )));
    }
    if (eff & NUC_RN_LAYOUT_BORDER_BOTTOM_WIDTH) != 0 && inline.border_bottom_width.is_finite() {
        out.push(Decl::BorderBottomStyle(schema::LineStyle::Solid));
        out.push(Decl::BorderBottomWidth(schema::Length::px(
            inline.border_bottom_width.max(0.0),
        )));
    }
    if (eff & NUC_RN_LAYOUT_BORDER_LEFT_WIDTH) != 0 && inline.border_left_width.is_finite() {
        out.push(Decl::BorderLeftStyle(schema::LineStyle::Solid));
        out.push(Decl::BorderLeftWidth(schema::Length::px(
            inline.border_left_width.max(0.0),
        )));
    }
}

#[inline]
fn fixed_lp_pt(lp: taffy::LengthPercentage) -> Option<f32> {
    let raw = lp.into_raw();
    if raw.tag() == taffy::CompactLength::LENGTH_TAG {
        Some(raw.value().max(0.0))
    } else {
        None
    }
}

/// Computes `taffy::LayoutStyle` and `Facts` for a node inside a Taffy island.
/// Preserves real `padding` and `border` for both `CssView` and direct foreign leaves so CSS
/// `box-sizing: content-box`/`border-box`, explicit `width`/`height`, and `min-width`/`min-height`
/// math matches CSS/Chrome; border-box ↔ content-box conversion for `NucRnMeasureFn` happens in
/// `IslandRun::measure_leaf`.
///
/// M-4: Never switches the whole node's `box-sizing` to `border-box` just because an inline sizing
/// field (e.g. `flex: 1`'s `flexBasis: 0` or `style={{ width: 120 }}`) is present. When the node
/// stays on CSS's implicit default `content-box` (neither CSS nor inline declared `box-sizing`),
/// converts ONLY the specific `PT` sizing declarations owned by `inline` from RN border-box to
/// Taffy content-box so CSS sizing properties on the same node keep their CSS `content-box` meaning.
fn compute_island_layout_style(
    rtl: bool,
    decls: &[Decl],
    lens: &Lens,
    calcs: &mut Calcs,
    inline: Option<&NucRnInlineLayout>,
    imp_layout_mask: u64,
    parent_is_row: Option<bool>,
) -> (taffy::LayoutStyle, Facts) {
    let base = css_layout::css_box_base(rtl);
    if let Some(il) = inline {
        let eff = il.layout_mask & !imp_layout_mask;
        if eff != 0 {
            let mut combined = Vec::with_capacity(decls.len() + 8);
            combined.extend_from_slice(decls);
            append_inline_layout_decls(decls, il, imp_layout_mask, &mut combined);

            const INLINE_SIZING_BITS: u64 = NUC_RN_LAYOUT_WIDTH
                | NUC_RN_LAYOUT_HEIGHT
                | NUC_RN_LAYOUT_MIN_WIDTH
                | NUC_RN_LAYOUT_MIN_HEIGHT
                | NUC_RN_LAYOUT_MAX_WIDTH
                | NUC_RN_LAYOUT_MAX_HEIGHT
                | NUC_RN_LAYOUT_FLEX_BASIS;
            let css_explicit_box_sizing = decls.iter().any(|d| matches!(d, Decl::BoxSizing(_)));
            if (eff & INLINE_SIZING_BITS) != 0
                && (eff & NUC_RN_LAYOUT_BOX_SIZING) == 0
                && !css_explicit_box_sizing
            {
                let mut probe_calcs = Calcs::default();
                let probe = css_layout::layout_facts(base.clone(), &combined, lens, &mut probe_calcs)
                    .style;
                if taffy::CoreStyle::box_sizing(&probe) == taffy::BoxSizing::ContentBox {
                    let pad = taffy::CoreStyle::padding(&probe);
                    let bdr = taffy::CoreStyle::border(&probe);
                    let horiz_inset = match (
                        fixed_lp_pt(pad.left),
                        fixed_lp_pt(pad.right),
                        fixed_lp_pt(bdr.left),
                        fixed_lp_pt(bdr.right),
                    ) {
                        (Some(pl), Some(pr), Some(bl), Some(br)) => Some(pl + pr + bl + br),
                        _ => None,
                    };
                    let vert_inset = match (
                        fixed_lp_pt(pad.top),
                        fixed_lp_pt(pad.bottom),
                        fixed_lp_pt(bdr.top),
                        fixed_lp_pt(bdr.bottom),
                    ) {
                        (Some(pt), Some(pb), Some(bt), Some(bb)) => Some(pt + pb + bt + bb),
                        _ => None,
                    };
                    if horiz_inset.unwrap_or(0.0) > 0.0 || vert_inset.unwrap_or(0.0) > 0.0 {
                        let flex_basis_inset = match (horiz_inset, vert_inset) {
                            (Some(h), Some(v)) if (h - v).abs() < 1e-4 => Some(h),
                            (Some(h), _) if parent_is_row == Some(true) => Some(h),
                            (_, Some(v)) if parent_is_row == Some(false) => Some(v),
                            _ => None,
                        };
                        let pct_minus_inset = |prop: StyleProp, p: f32, inset: f32| -> Decl {
                            Decl::Calc(
                                prop,
                                schema::Calc::sum([
                                    schema::Calc::Percent(p),
                                    schema::Calc::px(-inset),
                                ]),
                            )
                        };
                        for d in &mut combined[decls.len()..] {
                            match d {
                                Decl::Width(schema::Dimension::Length(l))
                                | Decl::MinWidth(schema::Dimension::Length(l))
                                | Decl::MaxWidth(schema::Dimension::Length(l)) => {
                                    if let Some(h) = horiz_inset {
                                        l.value = (l.value - h).max(0.0);
                                    }
                                }
                                Decl::Width(schema::Dimension::Percent(p)) => {
                                    if let Some(h) = horiz_inset
                                        && h > 0.0
                                    {
                                        *d = pct_minus_inset(StyleProp::Width, *p, h);
                                    }
                                }
                                Decl::MinWidth(schema::Dimension::Percent(p)) => {
                                    if let Some(h) = horiz_inset
                                        && h > 0.0
                                    {
                                        *d = pct_minus_inset(StyleProp::MinWidth, *p, h);
                                    }
                                }
                                Decl::MaxWidth(schema::Dimension::Percent(p)) => {
                                    if let Some(h) = horiz_inset
                                        && h > 0.0
                                    {
                                        *d = pct_minus_inset(StyleProp::MaxWidth, *p, h);
                                    }
                                }
                                Decl::Height(schema::Dimension::Length(l))
                                | Decl::MinHeight(schema::Dimension::Length(l))
                                | Decl::MaxHeight(schema::Dimension::Length(l)) => {
                                    if let Some(v) = vert_inset {
                                        l.value = (l.value - v).max(0.0);
                                    }
                                }
                                Decl::Height(schema::Dimension::Percent(p)) => {
                                    if let Some(v) = vert_inset
                                        && v > 0.0
                                    {
                                        *d = pct_minus_inset(StyleProp::Height, *p, v);
                                    }
                                }
                                Decl::MinHeight(schema::Dimension::Percent(p)) => {
                                    if let Some(v) = vert_inset
                                        && v > 0.0
                                    {
                                        *d = pct_minus_inset(StyleProp::MinHeight, *p, v);
                                    }
                                }
                                Decl::MaxHeight(schema::Dimension::Percent(p)) => {
                                    if let Some(v) = vert_inset
                                        && v > 0.0
                                    {
                                        *d = pct_minus_inset(StyleProp::MaxHeight, *p, v);
                                    }
                                }
                                Decl::FlexBasis(schema::Dimension::Length(l)) => {
                                    if let Some(ins) = flex_basis_inset {
                                        l.value = (l.value - ins).max(0.0);
                                    }
                                }
                                Decl::FlexBasis(schema::Dimension::Percent(p)) => {
                                    if let Some(ins) = flex_basis_inset
                                        && ins > 0.0
                                    {
                                        *d = pct_minus_inset(StyleProp::FlexBasis, *p, ins);
                                    }
                                }
                                _ => {}
                            }
                        }
                    }
                }
            }
            return css_layout::layout_facts(base, &combined, lens, calcs).into_parts();
        }
    }
    css_layout::layout_facts(base, decls, lens, calcs).into_parts()
}

impl crate::engine::NucRnEngine {
    /// Sets or clears inline React Native layout & visual override masks for `(surface_id, tag)`.
    /// Returns `1` if changed, `0` if unchanged or node not found.
    pub fn set_inline_layout(
        &mut self,
        surface_id: i32,
        tag: i32,
        inline: Option<NucRnInlineLayout>,
    ) -> i32 {
        let Some(idx) = self.tree.get_idx(surface_id, tag) else {
            return 0;
        };
        if !self.tree.node(idx).flags.has(NodeFlags::ALIVE) {
            return 0;
        }
        let normalized = inline.filter(|il| !il.is_empty());
        let (unchanged, layout_changed) = match (
            self.tree
                .node(idx)
                .full
                .as_deref()
                .and_then(|f| f.inline_layout.as_deref()),
            normalized.as_ref(),
        ) {
            (None, None) => (true, false),
            (Some(a), Some(b)) => (a.eq_masked(b), !a.eq_layout_masked(b)),
            (Some(a), None) => (false, a.layout_mask != 0),
            (None, Some(b)) => (false, b.layout_mask != 0),
        };
        if unchanged {
            return 0;
        }

        if normalized.is_none() && self.tree.node(idx).full.is_none() {
            return 0;
        }
        if !needs_full_node_data(&self.tree, idx) && self.tree.node(idx).full.is_none() {
            return 0;
        }

        let full = self
            .tree
            .node_mut(idx)
            .full
            .get_or_insert_with(|| Box::new(FullNodeData::default()));
        full.inline_layout = normalized.map(Box::new);

        self.mark_dirty_resolve(idx);
        if layout_changed {
            invalidate_layout_up(&mut self.tree, idx);
        }
        1
    }

    /// Updates Taffy layout style, `Calcs` handles, and `@container` metadata for `idx` without
    /// running `CssPaint`/`CssMotion` wire generation (used during intermediate `@container`
    /// convergence passes so paint and transitions execute once after convergence).
    pub(crate) fn apply_full_layout_only(
        &mut self,
        idx: u32,
        fr: crate::resolve::FullResolution,
        reads_container_conditions: bool,
        defer_paint_to_finalize: bool,
    ) {
        let _ = self.apply_full_layout_inner(
            idx,
            &fr,
            reads_container_conditions,
            defer_paint_to_finalize,
            None,
        );
    }

    fn apply_full_layout_inner(
        &mut self,
        idx: u32,
        fr: &crate::resolve::FullResolution,
        reads_container_conditions: bool,
        defer_paint_to_finalize: bool,
        cached_layout: Option<&CachedFullLayout>,
    ) -> (bool, bool, Option<CachedFullLayout>) {
        let is_css_view = self.tree.node(idx).kind == ComponentKind::CssView;
        let parent_idx = self.tree.node(idx).parent;
        let inline_copy = self
            .tree
            .node(idx)
            .full
            .as_deref()
            .and_then(|f| f.inline_layout.as_deref().copied());

        let parent_is_taffy = parent_idx != NO_NODE
            && parent_idx != ROOT_IDX
            && self.tree.node(parent_idx).kind == ComponentKind::CssView
            && !self
                .tree
                .node(parent_idx)
                .full
                .as_deref()
                .is_some_and(|pf| pf.yoga_passthrough);

        let (
            next_style,
            next_facts,
            next_calcs,
            cached_can_yoga_self,
            cached_can_yoga_self_block,
            cached_block_child_safe,
        ) = if let Some(cl) = cached_layout
            && inline_copy.is_none()
        {
            (
                cl.layout_style.clone(),
                cl.facts,
                Vec::new(),
                Some(cl.can_yoga_self),
                Some(cl.can_yoga_self_block),
                Some(cl.block_child_safe),
            )
        } else {
            let parent_is_row = if parent_idx != NO_NODE && parent_idx != ROOT_IDX {
                self.tree
                    .node(parent_idx)
                    .full
                    .as_deref()
                    .and_then(|pf| {
                        if pf.layout_style.display() == taffy::Display::Flex {
                            Some(matches!(
                                taffy::FlexboxContainerStyle::flex_direction(&pf.layout_style),
                                taffy::FlexDirection::Row | taffy::FlexDirection::RowReverse
                            ))
                        } else {
                            None
                        }
                    })
            } else {
                None
            };

            let (style, facts) = compute_island_layout_style(
                fr.rtl,
                &fr.decls,
                &fr.node_lens,
                &mut self.full.calcs,
                inline_copy.as_ref(),
                fr.important_layout_mask,
                parent_is_row,
            );
            let calcs = self.full.calcs.take_pending();
            self.full.calcs.claim(&calcs, idx as usize);
            (style, facts, calcs, None, None, None)
        };

        let now_s = self.motion.now_s();
        let surface_id = self.tree.node(idx).surface_id;
        let scale = self.full.effective_point_scale(surface_id, self.env.scale);
        let keywords = self
            .tree
            .node(idx)
            .inherited
            .as_deref()
            .is_some_and(css_paint::Inherited::interpolates_keywords);

        let reads_containers = fr.reads_container_units || reads_container_conditions;

        let can_yoga_children = is_css_view
            && can_yoga_passthrough_children(&self.tree, idx, next_style.display());

        let (
            layout_changed,
            order_or_contents_changed,
            container_changed,
            needs_wake,
            yoga_changed,
            is_yoga_now,
            is_block_candidate,
            new_cached_layout,
        ) = {
            let full = self
                .tree
                .node_mut(idx)
                .full
                .get_or_insert_with(|| Box::new(FullNodeData::default()));

            let prev_hidden = full.facts.hidden;
            let next_hidden = next_facts.hidden;
            let oc_changed = full.facts.order != next_facts.order
                || full.facts.contents != next_facts.contents;
            let ct_changed = full.container_type != fr.container_type
                || full.container_names != fr.container_names;
            let hidden_changed = prev_hidden != next_hidden;
            let oof_changed = full.facts.contains_oof != next_facts.contains_oof;

            let declared_ref = fr.declared_motion.as_deref();
            let has_running_layout = full.motion.as_deref().is_some_and(|m| {
                m.layout_target.is_some()
                    || !m.layout_calcs.is_empty()
                    || m.layout_frames
                    || m.layout_wake.is_some()
                    || m.transitions
                        .running
                        .iter()
                        .any(|r| css_motion::interp::is_layout(r.prop))
            });
            let run_layout_motion = is_css_view
                && !defer_paint_to_finalize
                && (declared_ref.is_some_and(Declared::transitions_layout) || has_running_layout);

            let calcs_empty = next_calcs.is_empty();
            let effective_style = if run_layout_motion {
                let m = full
                    .motion
                    .get_or_insert_with(|| Box::new(FullNodeMotion::default()));
                let entering = !full.has_layout_styled || (prev_hidden && !next_hidden);
                let skip_next = m.skip_next_transition && now_s <= m.skip_until;

                if next_hidden {
                    m.transitions.prune(now_s);
                    let before_meta: Vec<(StyleProp, Option<(f64, f64)>)> = m
                        .transitions
                        .running
                        .iter()
                        .filter(|r| css_motion::interp::is_layout(r.prop))
                        .map(|r| (r.prop, Some((r.created, r.delay))))
                        .collect();
                    for p in css_motion::interp::LAYOUT {
                        m.transitions.forget(p);
                    }
                    for (prop, meta) in before_meta {
                        m.note_transition(prop, meta, now_s);
                    }
                    m.layout_target = None;
                    if !m.layout_calcs.is_empty() {
                        self.full.calcs.release(std::mem::take(&mut m.layout_calcs));
                    }
                    m.layout_frames = false;
                    m.layout_wake = None;
                    if !full.calcs.is_empty() {
                        self.full.calcs.release(std::mem::take(&mut full.calcs));
                    }
                    full.calcs = next_calcs;
                    next_style
                } else {
                    if entering || skip_next {
                        for p in css_motion::interp::LAYOUT {
                            m.transitions.forget(p);
                        }
                        m.layout_target = None;
                        if !m.layout_calcs.is_empty() {
                            self.full.calcs.release(std::mem::take(&mut m.layout_calcs));
                        }
                        m.layout_frames = false;
                        m.layout_wake = None;
                    } else {
                        // Compare against the previous target while BOTH old `full.calcs` and
                        // `next_calcs` are still alive in `self.full.calcs`.
                        m.transitions.prune(now_s);
                        let mut changed_layout: Vec<(StyleProp, StyleValue, StyleValue)> =
                            Vec::new();
                        {
                            let old_target =
                                m.layout_target.as_ref().unwrap_or(&full.layout_style);
                            if old_target != &next_style {
                                for prop in css_motion::interp::LAYOUT {
                                    if layout_motion::raw(old_target, prop)
                                        == layout_motion::raw(&next_style, prop)
                                    {
                                        continue;
                                    }
                                    let a = layout_motion::get(
                                        old_target,
                                        prop,
                                        &self.full.calcs,
                                        keywords,
                                    );
                                    let b = layout_motion::get(
                                        &next_style,
                                        prop,
                                        &self.full.calcs,
                                        keywords,
                                    );
                                    changed_layout.push((prop, a, b));
                                }
                            }
                        }
                        for (prop, a, b) in changed_layout {
                            let before_meta = m.transition_meta(prop);
                            if let css_motion::Decision::Hold { .. } =
                                m.transitions.change(declared_ref, prop, &a, &b, now_s)
                            {
                                m.transitions.forget(prop);
                            }
                            m.note_transition(prop, before_meta, now_s);
                        }
                        // Cancel any running layout transition whose property is no longer matched
                        // by `transition-property` (CSS Transitions 1 §3).
                        let drop_props: Vec<(StyleProp, Option<(f64, f64)>)> = m
                            .transitions
                            .running
                            .iter()
                            .filter(|r| {
                                css_motion::interp::is_layout(r.prop)
                                    && !declared_ref
                                        .is_some_and(|d| d.transition_for(r.prop).is_some())
                            })
                            .map(|r| (r.prop, Some((r.created, r.delay))))
                            .collect();
                        for (prop, before_meta) in drop_props {
                            m.transitions.forget(prop);
                            m.note_transition(prop, before_meta, now_s);
                        }
                    }

                    if !full.calcs.is_empty() {
                        self.full.calcs.release(std::mem::take(&mut full.calcs));
                    }
                    full.calcs = next_calcs;

                    m.transitions.prune(now_s);
                    let any_layout_running = m
                        .transitions
                        .running
                        .iter()
                        .any(|r| css_motion::interp::is_layout(r.prop));
                    if any_layout_running {
                        let (stepped, step) = layout_motion::step_transitions(
                            &next_style,
                            &m.transitions,
                            now_s,
                            scale,
                            &mut self.full.calcs,
                        );
                        let next_motion_calcs = self.full.calcs.take_pending();
                        self.full.calcs.claim(&next_motion_calcs, idx as usize);
                        if !m.layout_calcs.is_empty() {
                            self.full.calcs.release(std::mem::take(&mut m.layout_calcs));
                        }
                        m.layout_calcs = next_motion_calcs;
                        m.layout_target = Some(next_style);
                        m.layout_frames = step.frames;
                        m.layout_wake = step.wake;
                        stepped
                    } else {
                        m.layout_target = None;
                        if !m.layout_calcs.is_empty() {
                            self.full.calcs.release(std::mem::take(&mut m.layout_calcs));
                        }
                        m.layout_frames = false;
                        m.layout_wake = None;
                        next_style
                    }
                }
            } else {
                if !full.calcs.is_empty() {
                    self.full.calcs.release(std::mem::take(&mut full.calcs));
                }
                full.calcs = next_calcs;
                next_style
            };

            let has_any_motion =
                run_layout_motion || fr.has_starting || fr.declared_motion.is_some() || full.motion.is_some();
            let can_yoga_self = if let Some(cached_flag) = cached_can_yoga_self {
                cached_flag && !has_any_motion
            } else {
                can_yoga_passthrough_self(
                    &fr.decls,
                    &effective_style,
                    &next_facts,
                    calcs_empty,
                    fr.box_needs,
                    fr.container_type,
                    reads_containers,
                    has_any_motion,
                )
            };
            let can_yoga_self_block = if let Some(cached_flag) = cached_can_yoga_self_block {
                cached_flag && !has_any_motion
            } else {
                can_yoga_passthrough_block_self(
                    &fr.decls,
                    &effective_style,
                    &next_facts,
                    calcs_empty,
                    fr.box_needs,
                    fr.container_type,
                    reads_containers,
                    has_any_motion,
                )
            };
            let block_child_safe = if let Some(cached_flag) = cached_block_child_safe {
                cached_flag
            } else {
                can_yoga_passthrough_block_child_self(
                    &fr.decls,
                    &effective_style,
                    &next_facts,
                    calcs_empty,
                )
            };

            full.can_yoga_self_block = can_yoga_self_block;
            full.block_child_safe = block_child_safe;

            let is_block_candidate =
                is_css_view && !parent_is_taffy && !defer_paint_to_finalize && can_yoga_self_block;
            let (next_yoga, next_yoga_block) = if is_css_view
                && !parent_is_taffy
                && !defer_paint_to_finalize
                && can_yoga_self
                && can_yoga_children
            {
                (true, false)
            } else if is_block_candidate {
                // Tentatively enter `YogaBlock` for fresh nodes or nodes already in `YogaBlock`
                // so steady-state `YogaBlock` AND steady-state `Taffy` blocks both finish in 1
                // pass; `walk_commit` verifies `can_yoga_passthrough_block_children` right after
                // the children loop and flips only when the final decision differs.
                let tentative = if full.has_layout_styled {
                    full.yoga_passthrough && full.yoga_passthrough_block
                } else {
                    true
                };
                (tentative, tentative)
            } else {
                (false, false)
            };
            let prev_yoga = full.yoga_passthrough;
            let prev_yoga_block = full.yoga_passthrough_block;
            full.yoga_passthrough = next_yoga;
            full.yoga_passthrough_block = next_yoga_block;
            let yoga_changed = (prev_yoga != next_yoga) || (prev_yoga_block != next_yoga_block);

            let new_cached = if cached_layout.is_none()
                && inline_copy.is_none()
                && calcs_empty
                && !run_layout_motion
                && !defer_paint_to_finalize
            {
                Some(CachedFullLayout {
                    layout_style: effective_style.clone(),
                    facts: next_facts,
                    can_yoga_self,
                    can_yoga_self_block,
                    block_child_safe,
                })
            } else {
                None
            };

            let style_changed = full.layout_style != effective_style;
            full.layout_style = effective_style;
            if !next_hidden {
                full.has_layout_styled = true;
            }
            full.facts = next_facts;
            full.important_layout_mask = fr.important_layout_mask;
            full.important_visual_mask = fr.important_visual_mask;
            full.container_type = fr.container_type;
            if full.container_names != fr.container_names {
                full.container_names = fr.container_names.clone();
            }
            full.reads_containers = reads_containers;

            if is_css_view {
                full.paint_box_needs = fr.box_needs;
                full.paint_lens = fr.node_lens;
                if defer_paint_to_finalize {
                    // Preserve declarations & motion metadata so `finalize_island_paint_and_motion`
                    // computes final paint and transitions once after `@container` convergence.
                    full.paint_needs_margin = decls_need_margin(&fr.decls);
                    full.paint_decls = fr.decls.clone();
                    full.paint_box_due = fr.box_needs != BoxNeeds::Nothing;
                    full.container_restyled = true;
                    if fr.declared_motion.is_some() || fr.has_starting || full.motion.is_some() {
                        let m = full
                            .motion
                            .get_or_insert_with(|| Box::new(FullNodeMotion::default()));
                        m.declared = fr.declared_motion.clone();
                        m.hidden = full.facts.hidden;
                        m.anim_used_dark = fr.used_dark;
                        m.anim_rtl = fr.rtl;
                        if m
                            .declared
                            .as_ref()
                            .is_some_and(|d| !d.animations.is_empty())
                        {
                            m.anim_decls = full.paint_decls.clone();
                            m.animations_due = true;
                        } else {
                            m.anim_decls = Box::new([]);
                            if !m.animations.is_empty() || !m.sent_animations.is_empty() {
                                m.animations_due = true;
                            }
                        }
                    }
                } else if fr.box_needs != BoxNeeds::Nothing
                    || fr.declared_motion.is_some()
                    || fr.has_starting
                {
                    full.paint_needs_margin = decls_need_margin(&fr.decls);
                    full.paint_decls = fr.decls.clone();
                    full.paint_box_due = fr.box_needs != BoxNeeds::Nothing;
                } else {
                    full.paint_needs_margin = false;
                    if !full.paint_decls.is_empty() {
                        full.paint_decls = Box::new([]);
                    }
                    full.paint_box_due = false;
                }
            }
            let wake_needed = full
                .motion
                .as_deref()
                .is_some_and(FullNodeMotion::needs_wake);
            (
                style_changed || oc_changed || ct_changed || hidden_changed || oof_changed || yoga_changed,
                oc_changed,
                ct_changed,
                wake_needed,
                yoga_changed,
                next_yoga,
                is_block_candidate,
                new_cached,
            )
        };

        if is_css_view && !defer_paint_to_finalize {
            self.full.sync_holding_registration(idx, needs_wake);
        }

        if container_changed {
            let ct = self
                .tree
                .node(idx)
                .full
                .as_deref()
                .map_or(ContainerType::Normal, |f| f.container_type);
            self.full.sync_container_registration(idx, ct);
            self.mark_container_descendants_dirty(idx);
        }

        if order_or_contents_changed || yoga_changed {
            self.full.bump_layout_prep_gen();
            if parent_idx != NO_NODE && parent_idx != ROOT_IDX {
                self.full.defer_layout_children(parent_idx);
            }
        }
        if is_css_view && !is_yoga_now {
            self.full.defer_layout_children(idx);
        }
        if yoga_changed && !is_yoga_now {
            invalidate_layout_subtree(&mut self.tree, idx);
        } else if layout_changed && (!is_yoga_now || yoga_changed) {
            invalidate_layout_up(&mut self.tree, idx);
        }

        (yoga_changed, is_block_candidate, new_cached_layout)
    }

    /// Runs only the layout half of full-profile resolution (before children are walked).
    /// Returns `(yoga_changed, is_block_candidate, new_cached_layout)`.
    pub(crate) fn apply_full_layout_for_commit(
        &mut self,
        idx: u32,
        fr: &crate::resolve::FullResolution,
        reads_container_conditions: bool,
        cached_layout: Option<&CachedFullLayout>,
    ) -> (bool, bool, Option<CachedFullLayout>) {
        self.apply_full_layout_inner(idx, fr, reads_container_conditions, false, cached_layout)
    }

    /// Runs the paint/motion half of full-profile resolution for a `CssView` node once its final
    /// `yoga_passthrough` mode is known. Returns `(needs_view, has_motion)`.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn apply_css_view_commit_paint(
        &mut self,
        idx: u32,
        fr: &crate::resolve::FullResolution,
        watched_states: u32,
        parent_inherited: &css_paint::Inherited,
        parent_vars: Option<&Vars>,
        parent_em: f32,
        base_lens: &Lens,
    ) -> (bool, bool) {
        if self.tree.node(idx).kind != ComponentKind::CssView {
            return (false, false);
        }
        let has_motion_decl = fr.declared_motion.is_some() || fr.has_starting;
        let decls_for_anim = if fr
            .declared_motion
            .as_ref()
            .is_some_and(|d| !d.animations.is_empty())
        {
            fr.decls.clone()
        } else {
            Box::new([])
        };
        let ctx = paint_motion::CommitPaintCtx {
            decls: &fr.decls,
            visual_props: &fr.visual_props,
            box_needs: fr.box_needs,
            node_lens: fr.node_lens,
            used_dark: fr.used_dark,
            rtl: fr.rtl,
            declared_motion: fr.declared_motion.clone(),
            has_starting: fr.has_starting,
            anim_decls: decls_for_anim,
            watched_states,
            parent_inherited,
            parent_vars,
            parent_em,
            base_lens,
        };
        let needs_view = self.update_css_view_commit_paint_motion(idx, ctx);
        let has_motion = self
            .tree
            .node(idx)
            .full
            .as_deref()
            .is_some_and(|f| f.motion.is_some())
            || has_motion_decl;
        (needs_view, has_motion)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::NucRnEngine;

    fn compile_rn_full(css: &str) -> Vec<u8> {
        let out = css_compiler::compile_for(&[("test.css", css)], css_compiler::TargetProfile::RnFull)
            .expect("compile rn-full");
        postcard::to_allocvec(&out.sheet).expect("encode sheet")
    }

    #[test]
    fn full_node_data_allocated_only_for_css_view_and_direct_children_and_zero_calc_leaks() {
        let mut engine = NucRnEngine::new();
        let bytes = compile_rn_full(
            ".box { width: calc(50% - 10px); padding: 8px; } .plain { width: calc(25% + 4px); }",
        );
        engine.set_stylesheet(&bytes).unwrap();

        engine.upsert_node(1, 1, 0, ComponentKind::View as u32, "plain", &[], &[]);
        engine.upsert_node(1, 2, 1, ComponentKind::Text as u32, "plain", &[], &[]);
        engine.upsert_node(1, 10, 1, ComponentKind::CssView as u32, "box", &[], &[]);
        engine.upsert_node(1, 11, 10, ComponentKind::Text as u32, "plain", &[], &[]);
        engine.upsert_node(1, 12, 11, ComponentKind::Text as u32, "plain", &[], &[]);
        engine.commit(1, |_| {});

        let idx1 = engine.tree.get_idx(1, 1).unwrap();
        let idx2 = engine.tree.get_idx(1, 2).unwrap();
        let idx10 = engine.tree.get_idx(1, 10).unwrap();
        let idx11 = engine.tree.get_idx(1, 11).unwrap();
        let idx12 = engine.tree.get_idx(1, 12).unwrap();

        assert!(engine.tree.node(idx1).full.is_none());
        assert!(engine.tree.node(idx2).full.is_none());
        assert!(engine.tree.node(idx10).full.is_some());
        assert!(engine.tree.node(idx11).full.is_some());
        assert!(engine.tree.node(idx12).full.is_none());
        assert!(is_taffy_island_root(&engine.tree, idx10));
        assert!(!is_taffy_island_root(&engine.tree, idx11));
        assert_eq!(engine.full.calcs.live(), 2);

        engine.upsert_node(1, 10, 1, ComponentKind::CssView as u32, "", &[], &[]);
        engine.commit(1, |_| {});
        assert_eq!(engine.full.calcs.live(), 1);

        engine.remove_surface(1);
        assert_eq!(engine.full.calcs.live(), 0);
        assert!(engine.full.containers.is_empty());
    }

    #[test]
    fn inline_gap_infers_flex_and_preserves_explicit_container_styles() {
        use taffy::Display::{Block, Flex, Grid};

        let mut engine = NucRnEngine::new();
        let bytes = compile_rn_full(
            ".child { width: 30px; height: 26px; } \
             .axis { flex-direction: row; } .block { display: block; } \
             .grid { display: grid; grid-template-columns: 30px 30px; } \
             .row { display: flex; flex-direction: row; width: 200px; } .hidden { display: none; } \
             .only { gap: 9px; } .forced { row-gap: 6px !important; } \
             .locked { gap: 6px !important; }",
        );
        engine.set_stylesheet(&bytes).unwrap();
        let view = ComponentKind::CssView as u32;
        engine.upsert_node(1, 1, 0, view, "", &[], &[]);
        for tag in [2, 3] {
            engine.upsert_node(1, tag, 1, view, "child", &[], &[]);
        }
        let mut layout = |class: &str, mask: u64, gap: NucRnDim| {
            engine.upsert_node(1, 1, 0, view, class, &[], &[]);
            let inline = (mask != 0).then_some(NucRnInlineLayout {
                layout_mask: mask,
                row_gap: gap,
                column_gap: gap,
                ..Default::default()
            });
            engine.set_inline_layout(1, 1, inline);
            engine.commit(1, |_| {});
            let idx = engine.tree.get_idx(1, 1).unwrap();
            let style = &engine.tree.node(idx).full.as_ref().unwrap().layout_style;
            let display = style.display();
            if display == taffy::Display::None {
                return None;
            }
            let frames = island_frames(&mut engine);
            let [(1, .., height), (2, ..), (3, x, y, ..)] = frames.as_slice() else {
                panic!("unexpected frames: {frames:?}");
            };
            Some((display, (*x, *y), *height))
        };

        let row = NUC_RN_LAYOUT_ROW_GAP;
        let col = NUC_RN_LAYOUT_COLUMN_GAP;
        let both = row | col;
        let nine = NucRnDim::pt(9.0);
        let block = Some((Block, (0.0, 26.0), 52.0));
        let spaced = Some((Flex, (0.0, 35.0), 61.0));
        assert_eq!(layout("", both, nine), spaced);
        assert_eq!(layout("", col, nine), Some((Flex, (0.0, 26.0), 52.0)));
        assert_eq!(layout("", row, nine), spaced);
        assert_eq!(layout("axis", both, nine), Some((Flex, (39.0, 0.0), 26.0)));
        assert_eq!(
            layout("axis", both, NucRnDim::pt(0.0)),
            Some((Flex, (30.0, 0.0), 26.0))
        );
        assert_eq!(layout("axis", 0, nine), block);
        assert_eq!(layout("only", 0, nine), block);
        assert_eq!(layout("block", both, nine), block);
        assert_eq!(layout("grid", both, nine), Some((Grid, (39.0, 0.0), 26.0)));
        assert_eq!(
            layout("row", col, NucRnDim::percent(10.0)),
            Some((Flex, (50.0, 0.0), 26.0))
        );
        assert_eq!(layout("locked", both, nine), block);
        assert_eq!(
            layout("forced", both, nine),
            Some((Flex, (0.0, 32.0), 58.0))
        );
        assert_eq!(layout("hidden", both, nine), None);
        assert_eq!(layout("", both, nine), spaced);
    }

    #[test]
    fn inline_gap_ignores_unselected_and_unusable_dimensions() {
        for dim in [
            NucRnDim::UNDEFINED,
            NucRnDim::AUTO,
            NucRnDim::pt(f32::NAN),
            NucRnDim::percent(f32::INFINITY),
        ] {
            let inline = NucRnInlineLayout {
                layout_mask: NUC_RN_LAYOUT_ROW_GAP,
                row_gap: dim,
                column_gap: NucRnDim::pt(9.0),
                ..Default::default()
            };
            let mut decls = Vec::new();
            append_inline_layout_decls(&[], &inline, 0, &mut decls);
            assert!(decls.is_empty(), "{dim:?}");
        }
    }

    #[test]
    fn inline_layout_works_without_css_and_respects_important_cascade() {
        let mut engine = NucRnEngine::new();
        let bytes = compile_rn_full(
            ".p-4 { padding: 16px; } \
             .w-50 { width: 50px; } \
             .w-imp { width: 80px !important; } \
             .child { width: 30px; height: 20px; }",
        );
        engine.set_stylesheet(&bytes).unwrap();

        // 1. Pure inline style: `<CssView style={{ height: 40, flexDirection: 'row' }}>`
        engine.upsert_node(1, 1, 0, ComponentKind::CssView as u32, "", &[], &[]);
        engine.upsert_node(1, 2, 1, ComponentKind::CssView as u32, "child", &[], &[]);
        engine.upsert_node(1, 3, 1, ComponentKind::CssView as u32, "child", &[], &[]);
        let row_inline = NucRnInlineLayout {
            layout_mask: NUC_RN_LAYOUT_HEIGHT | NUC_RN_LAYOUT_FLEX_DIRECTION,
            height: NucRnDim::pt(40.0),
            flex_direction: NUC_RN_FLEX_DIR_ROW,
            ..Default::default()
        };
        assert_eq!(engine.set_inline_layout(1, 1, Some(row_inline)), 1);
        assert_eq!(engine.set_inline_layout(1, 1, Some(row_inline)), 0);
        engine.commit(1, |_| {});

        let mut frames = Vec::new();
        let res = engine
            .layout_island(
                1,
                1,
                200.0,
                f32::NAN,
                200.0,
                400.0,
                NUC_RN_SPACE_DEFINITE,
                NUC_RN_SPACE_DEFINITE,
                2.0,
                NUC_RN_LAYOUT_FLAG_NONE,
                |_, _, _, _, _, _, _| NucRnSize::default(),
                |f| frames.push(*f),
            )
            .expect("layout island 1");
        assert!((res.root_height - 40.0).abs() < 0.01);
        let f2 = frames.iter().find(|f| f.tag == 2).unwrap();
        let f3 = frames.iter().find(|f| f.tag == 3).unwrap();
        assert!((f2.x - 0.0).abs() < 0.01 && (f3.x - 30.0).abs() < 0.01);
        assert!((f2.y - 0.0).abs() < 0.01 && (f3.y - 0.0).abs() < 0.01);

        // 2. `<CssView className="p-4 w-50" style={{ width: 120 }}>` (real C++ payload: NO manual
        //    `NUC_RN_LAYOUT_BOX_SIZING` bit): inline sizing defaults to border-box (120) while keeping p-4!
        engine.upsert_node(1, 10, 0, ComponentKind::CssView as u32, "p-4 w-50", &[], &[]);
        let w120 = NucRnInlineLayout {
            layout_mask: NUC_RN_LAYOUT_WIDTH,
            width: NucRnDim::pt(120.0),
            ..Default::default()
        };
        assert_eq!(engine.set_inline_layout(1, 10, Some(w120)), 1);
        engine.commit(1, |_| {});
        let mut frames2 = Vec::new();
        let res2 = engine
            .layout_island(
                1,
                10,
                f32::NAN,
                f32::NAN,
                400.0,
                400.0,
                NUC_RN_SPACE_DEFINITE,
                NUC_RN_SPACE_DEFINITE,
                2.0,
                NUC_RN_LAYOUT_FLAG_NONE,
                |_, _, _, _, _, _, _| NucRnSize::default(),
                |f| frames2.push(*f),
            )
            .expect("layout island 10");
        assert!((res2.root_width - 120.0).abs() < 0.01);
        let f10 = frames2.iter().find(|f| f.tag == 10).unwrap();
        assert!((f10.padding_left - 16.0).abs() < 0.01 && (f10.padding_top - 16.0).abs() < 0.01);

        // 3. `!important` CSS width beats inline width (80px + 32px padding = 112px in default
        //    content-box when `width` is owned by `!important` CSS and no box-sizing is set; or
        //    80px when inline sets box-sizing: border-box).
        engine.upsert_node(
            1,
            10,
            0,
            ComponentKind::CssView as u32,
            "p-4 w-imp",
            &[],
            &[],
        );
        engine.commit(1, |_| {});
        let res3 = engine
            .layout_island(
                1,
                10,
                f32::NAN,
                f32::NAN,
                400.0,
                400.0,
                NUC_RN_SPACE_DEFINITE,
                NUC_RN_SPACE_DEFINITE,
                2.0,
                NUC_RN_LAYOUT_FLAG_NONE,
                |_, _, _, _, _, _, _| NucRnSize::default(),
                |_| {},
            )
            .expect("layout island 10 !important");
        assert!((res3.root_width - 112.0).abs() < 0.01);
    }

    #[test]
    fn box_sizing_unification_all_five_combinations_and_flex_shorthand_and_visual_only_dirty() {
        let mut engine = NucRnEngine::new();
        let bytes = compile_rn_full(
            ".row { display: flex; flex-direction: row; width: 200px; } \
             .p4 { padding: 16px; } \
             .w120 { width: 120px; } \
             .w50 { width: 200px; } \
             .minh10 { min-height: 40px; } \
             .bb { box-sizing: border-box; } \
             .bc { box-sizing: content-box; } \
             .bc-imp { box-sizing: content-box !important; } \
             .a { width: 10px; height: 20px; } \
             .b { width: 90px; height: 20px; }",
        );
        engine.set_stylesheet(&bytes).unwrap();

        let measure_width = |eng: &mut NucRnEngine, root: i32, target: i32| -> f32 {
            let mut frames = Vec::new();
            eng.layout_island(
                1,
                root,
                f32::NAN,
                f32::NAN,
                400.0,
                400.0,
                NUC_RN_SPACE_DEFINITE,
                NUC_RN_SPACE_DEFINITE,
                2.0,
                NUC_RN_LAYOUT_FLAG_NONE,
                |_, _, _, _, _, _, _| NucRnSize::default(),
                |f| frames.push(*f),
            )
            .expect("layout island");
            frames.iter().find(|f| f.tag == target).unwrap().width
        };

        // Container root (100) + inner CssView (101)
        engine.upsert_node(1, 100, 0, ComponentKind::CssView as u32, "", &[], &[]);
        engine.upsert_node(1, 101, 100, ComponentKind::CssView as u32, "p4 w120", &[], &[]);
        engine.commit(1, |_| {});

        // 1. Pure CSS `w120 p4` (no box-sizing): content-box -> 152 on inner!
        assert!((measure_width(&mut engine, 100, 101) - 152.0).abs() < 0.01);

        // 2. Pure CSS `w120 p4 bb`: border-box -> 120!
        engine.upsert_node(1, 101, 100, ComponentKind::CssView as u32, "p4 w120 bb", &[], &[]);
        engine.commit(1, |_| {});
        assert!((measure_width(&mut engine, 100, 101) - 120.0).abs() < 0.01);

        // 3. Inline `width: 120` + CSS `p4` (no CSS box-sizing, no inline boxSizing): border-box -> 120!
        engine.upsert_node(1, 101, 100, ComponentKind::CssView as u32, "p4", &[], &[]);
        let inline_w = NucRnInlineLayout {
            layout_mask: NUC_RN_LAYOUT_WIDTH,
            width: NucRnDim::pt(120.0),
            ..Default::default()
        };
        engine.set_inline_layout(1, 101, Some(inline_w));
        engine.commit(1, |_| {});
        assert!((measure_width(&mut engine, 100, 101) - 120.0).abs() < 0.01);

        // 4. Inline `width: 120` + CSS `p4 bc`: explicit CSS content-box -> 152!
        engine.upsert_node(1, 101, 100, ComponentKind::CssView as u32, "p4 bc", &[], &[]);
        engine.commit(1, |_| {});
        assert!((measure_width(&mut engine, 100, 101) - 152.0).abs() < 0.01);

        // 5a. Inline `width: 120, boxSizing: 'border-box'` vs normal CSS `p4 bc`: inline wins -> 120!
        let inline_w_bb = NucRnInlineLayout {
            layout_mask: NUC_RN_LAYOUT_WIDTH | NUC_RN_LAYOUT_BOX_SIZING,
            width: NucRnDim::pt(120.0),
            box_sizing: NUC_RN_BOX_SIZING_BORDER_BOX,
            ..Default::default()
        };
        engine.set_inline_layout(1, 101, Some(inline_w_bb));
        engine.commit(1, |_| {});
        assert!((measure_width(&mut engine, 100, 101) - 120.0).abs() < 0.01);

        // 5b. Inline `width: 120, boxSizing: 'border-box'` vs CSS `p4 bc-imp` (`!important`): CSS wins -> 152!
        engine.upsert_node(1, 101, 100, ComponentKind::CssView as u32, "p4 bc-imp", &[], &[]);
        engine.commit(1, |_| {});
        assert!((measure_width(&mut engine, 100, 101) - 152.0).abs() < 0.01);

        // Visual-only inline update MUST NOT dirty layout (`layout_dirty` stays false)!
        let meta_clean = engine.get_css_view_meta(1, 100).unwrap();
        assert_eq!(meta_clean.layout_dirty, 0);
        let mut vis_only = inline_w_bb;
        vis_only.visual_mask = NUC_RN_VISUAL_BACKGROUND_COLOR;
        assert_eq!(engine.set_inline_layout(1, 101, Some(vis_only)), 1);
        let meta_after_vis = engine.get_css_view_meta(1, 100).unwrap();
        assert_eq!(
            meta_after_vis.layout_dirty, 0,
            "visual_mask-only update must not call invalidate_layout_up"
        );

        // Maj-3 + m1: Two siblings in a 200px flex row with RN `style={{ flex: 1 }}`
        // (`flexGrow=1, flexShrink=0, flexBasis=0pt`, matching Yoga `Node::resolveFlexShrink`)
        // and different intrinsic widths split 100/100!
        engine.upsert_node(1, 200, 0, ComponentKind::CssView as u32, "row", &[], &[]);
        engine.upsert_node(1, 201, 200, ComponentKind::CssView as u32, "a", &[], &[]);
        engine.upsert_node(1, 202, 200, ComponentKind::CssView as u32, "b", &[], &[]);
        let flex1 = NucRnInlineLayout {
            layout_mask: NUC_RN_LAYOUT_FLEX_GROW
                | NUC_RN_LAYOUT_FLEX_SHRINK
                | NUC_RN_LAYOUT_FLEX_BASIS,
            flex_grow: 1.0,
            flex_shrink: 0.0,
            flex_basis: NucRnDim::pt(0.0),
            ..Default::default()
        };
        engine.set_inline_layout(1, 201, Some(flex1));
        engine.set_inline_layout(1, 202, Some(flex1));
        engine.commit(1, |_| {});
        let mut row_frames = Vec::new();
        engine
            .layout_island(
                1,
                200,
                200.0,
                f32::NAN,
                200.0,
                400.0,
                NUC_RN_SPACE_DEFINITE,
                NUC_RN_SPACE_DEFINITE,
                2.0,
                NUC_RN_LAYOUT_FLAG_NONE,
                |_, _, _, _, _, _, _| NucRnSize::default(),
                |f| row_frames.push(*f),
            )
            .expect("layout flex row");
        let w201 = row_frames.iter().find(|f| f.tag == 201).unwrap().width;
        let w202 = row_frames.iter().find(|f| f.tag == 202).unwrap().width;
        assert!((w201 - 100.0).abs() < 0.01 && (w202 - 100.0).abs() < 0.01);

        // M-4 Mixed Case A: `<CssView className="w50 p4" style={{ flex: 1 }}>` (non-flex block
        // container so `width` governs). Inline `flex: 1` MUST NOT switch the node's CSS `width: 200px`
        // to border-box — CSS `width` stays `content-box` (`200 + 32 = 232px`) on both root and inner!
        engine.upsert_node(1, 300, 0, ComponentKind::CssView as u32, "", &[], &[]);
        engine.upsert_node(1, 301, 300, ComponentKind::CssView as u32, "w50 p4", &[], &[]);
        engine.set_inline_layout(1, 301, Some(flex1));
        engine.commit(1, |_| {});
        assert!(
            (measure_width(&mut engine, 300, 301) - 232.0).abs() < 0.01,
            "M-4 Mixed A: inline flex:1 must keep CSS width content-box (232)"
        );

        // M-4 Mixed Case B: `<CssView className="minh10 p4" style={{ width: 120 }}>`:
        // inline `width: 120` is border-box (120px) while CSS `min-height: 40px` stays content-box
        // (`40 + 32 = 72px`) — matching root Yoga + `adjustCssViewRootContentBox`!
        engine.upsert_node(1, 302, 300, ComponentKind::CssView as u32, "minh10 p4", &[], &[]);
        engine.set_inline_layout(1, 302, Some(inline_w));
        engine.commit(1, |_| {});
        let mut mixed_frames = Vec::new();
        engine
            .layout_island(
                1,
                300,
                f32::NAN,
                f32::NAN,
                400.0,
                400.0,
                NUC_RN_SPACE_DEFINITE,
                NUC_RN_SPACE_DEFINITE,
                2.0,
                NUC_RN_LAYOUT_FLAG_NONE,
                |_, _, _, _, _, _, _| NucRnSize::default(),
                |f| mixed_frames.push(*f),
            )
            .expect("layout mixed B");
        let f302 = mixed_frames.iter().find(|f| f.tag == 302).unwrap();
        assert!(
            (f302.width - 120.0).abs() < 0.01 && (f302.height - 72.0).abs() < 0.01,
            "M-4 Mixed B: expected (120, 72), got ({}, {})",
            f302.width,
            f302.height
        );

        // M-A: Inline percent sizing (`<CssView className="p4" style={{ width: '50%' }}>`) inside
        // a 200pt container with implicit CSS `content-box` rewrites to `calc(50% - 32px)` so
        // final border-box width is exactly 100pt (matching Yoga root), NOT 132pt!
        engine.upsert_node(1, 400, 0, ComponentKind::CssView as u32, "row", &[], &[]);
        engine.upsert_node(1, 401, 400, ComponentKind::CssView as u32, "p4", &[], &[]);
        let inline_w_pct = NucRnInlineLayout {
            layout_mask: NUC_RN_LAYOUT_WIDTH,
            width: NucRnDim {
                value: 50.0,
                unit: NUC_RN_DIM_PERCENT,
                _pad: [0; 3],
            },
            ..Default::default()
        };
        engine.set_inline_layout(1, 401, Some(inline_w_pct));
        engine.commit(1, |_| {});
        let mut pct_frames = Vec::new();
        engine
            .layout_island(
                1,
                400,
                200.0,
                f32::NAN,
                200.0,
                400.0,
                NUC_RN_SPACE_DEFINITE,
                NUC_RN_SPACE_DEFINITE,
                2.0,
                NUC_RN_LAYOUT_FLAG_NONE,
                |_, _, _, _, _, _, _| NucRnSize::default(),
                |f| pct_frames.push(*f),
            )
            .expect("layout inline percent");
        let f401 = pct_frames.iter().find(|f| f.tag == 401).unwrap();
        assert!(
            (f401.width - 100.0).abs() < 0.01,
            "M-A: inline width 50% + p4 in 200pt container must be 100pt border-box, got {}",
            f401.width
        );
    }

    #[test]
    fn inline_visual_filters_normal_css_paint_but_keeps_important_css() {
        let mut engine = NucRnEngine::new();
        let bytes = compile_rn_full(
            ".card { background-color: #0000ff; opacity: 0.5; border-radius: 25%; width: 100px; height: 60px; } \
             .imp-bg { background-color: #00ff00 !important; opacity: 0.5; border-radius: 25%; width: 100px; height: 60px; }",
        );
        engine.set_stylesheet(&bytes).unwrap();

        // Normal CSS background-color is suppressed when inline visual backgroundColor is set,
        // while non-overridden CSS opacity (pre-layout) and border-radius (post-layout) remain.
        engine.upsert_node(1, 1, 0, ComponentKind::CssView as u32, "card", &[], &[]);
        let inline_bg = NucRnInlineLayout {
            visual_mask: NUC_RN_VISUAL_BACKGROUND_COLOR,
            ..Default::default()
        };
        assert_eq!(engine.set_inline_layout(1, 1, Some(inline_bg)), 1);
        engine.commit(1, |_| {});

        let idx1 = engine.tree.get_idx(1, 1).unwrap();
        {
            let f1 = engine.tree.node(idx1).full.as_deref().unwrap();
            assert!(
                !f1.paint_list
                    .iter()
                    .any(|(p, _)| *p == StyleProp::BackgroundColor),
                "normal CSS background-color must be filtered in commit"
            );
            assert!(
                f1.paint_list.iter().any(|(p, _)| *p == StyleProp::Opacity),
                "non-overridden CSS opacity must remain in commit paint_list"
            );
            assert!(f1.needs_view);
        }

        // Run layout_island to verify finalize_island_paint_and_motion also filters inline visual
        // props while preserving box-dependent border-radius!
        engine
            .layout_island(
                1,
                1,
                f32::NAN,
                f32::NAN,
                400.0,
                400.0,
                NUC_RN_SPACE_DEFINITE,
                NUC_RN_SPACE_DEFINITE,
                2.0,
                NUC_RN_LAYOUT_FLAG_NONE,
                |_, _, _, _, _, _, _| NucRnSize::default(),
                |_| {},
            )
            .expect("layout island");
        {
            let f1_post = engine.tree.node(idx1).full.as_deref().unwrap();
            assert!(
                !f1_post
                    .paint_list
                    .iter()
                    .any(|(p, _)| *p == StyleProp::BackgroundColor),
                "normal CSS background-color must remain filtered after post-layout finalize"
            );
            assert!(
                f1_post
                    .paint_list
                    .iter()
                    .any(|(p, _)| *p == StyleProp::BorderTopLeftRadius),
                "non-overridden CSS border-radius must remain in post-layout paint_list"
            );
        }

        // `!important` CSS background-color wins over inline backgroundColor and stays in paint_list.
        engine.upsert_node(1, 1, 0, ComponentKind::CssView as u32, "imp-bg", &[], &[]);
        engine.commit(1, |_| {});

        let f1_imp = engine.tree.node(idx1).full.as_deref().unwrap();
        assert!(
            f1_imp
                .paint_list
                .iter()
                .any(|(p, _)| *p == StyleProp::BackgroundColor),
            "!important CSS background-color must remain in paint_list over inline backgroundColor"
        );
    }

    #[test]
    fn margin_transition_skips_paint_recompute_except_clip_path_margin_box_and_emits_layout_flag() {
        let mut engine = NucRnEngine::new();
        let bytes = compile_rn_full(
            ".root { display: flex; flex-direction: column; width: 320px; } \
             .card { width: 300px; height: 180px; border-radius: 18px; \
                     background-image: linear-gradient(135deg, #111 0%, #555 50%, #999 100%); \
                     margin-top: -80px; transition: margin-top 400ms linear; } \
             .card[data-open] { margin-top: 14px; } \
             .clipped { width: 100px; height: 60px; clip-path: inset(0px) margin-box; \
                        margin-top: 0px; transition: margin-top 400ms linear; } \
             .clipped[data-open] { margin-top: 24px; }",
        );
        engine.set_stylesheet(&bytes).unwrap();
        engine.set_now_ms(1000.0);

        engine.upsert_node(1, 1, 0, ComponentKind::CssView as u32, "root", &[], &[]);
        engine.upsert_node(1, 2, 1, ComponentKind::CssView as u32, "card", &[], &[]);
        engine.upsert_node(1, 3, 1, ComponentKind::CssView as u32, "clipped", &[], &[]);
        engine.commit(1, |_| {});

        let layout_pass = |eng: &mut NucRnEngine| {
            eng.layout_island(
                1,
                1,
                320.0,
                f32::NAN,
                320.0,
                800.0,
                NUC_RN_SPACE_DEFINITE,
                NUC_RN_SPACE_DEFINITE,
                3.0,
                NUC_RN_LAYOUT_FLAG_NONE,
                |_, _, _, _, _, _, _| NucRnSize::default(),
                |_| {},
            )
            .expect("layout_island");
        };

        layout_pass(&mut engine);
        let idx2 = engine.tree.get_idx(1, 2).unwrap();
        let idx3 = engine.tree.get_idx(1, 3).unwrap();
        assert!(!engine.tree.node(idx2).full.as_deref().unwrap().paint_needs_margin);
        assert!(engine.tree.node(idx3).full.as_deref().unwrap().paint_needs_margin);

        let rev2_initial = engine.get_paint_bytes(1, 2).unwrap().1;
        let rev3_initial = engine.get_paint_bytes(1, 3).unwrap().1;

        // Trigger margin-top transition on `.card` ONLY -> zero paint recomputations during ticks,
        // and `motion_tick` emits `NUC_RN_MOTION_FRAME_CSS_VIEW_LAYOUT` (not `CSS_VIEW_PAINT`).
        engine.set_now_ms(1100.0);
        engine.upsert_node(
            1,
            2,
            1,
            ComponentKind::CssView as u32,
            "card",
            &[("data-open", "1")],
            &[],
        );
        engine.commit(1, |_| {});
        layout_pass(&mut engine);

        let recomputes_before_ticks = engine.full.paint_recompute_count;
        let prep_gen_before = engine.full.layout_prep_gen;

        for step in 1..=5 {
            let mut flags_seen = Vec::new();
            engine.motion_tick(
                1100.0 + f64::from(step) * 50.0,
                |p, fl| flags_seen.push((p.tag, fl)),
                |_| {},
            );
            assert_eq!(
                flags_seen,
                vec![(2, NUC_RN_MOTION_FRAME_CSS_VIEW_LAYOUT)],
                "layout-only tick must emit CSS_VIEW_LAYOUT without CSS_VIEW_PAINT"
            );
            layout_pass(&mut engine);
        }
        assert_eq!(
            engine.full.paint_recompute_count, recomputes_before_ticks,
            "gradient card must not recompute paint during margin-top transition"
        );
        assert_eq!(
            engine.get_paint_bytes(1, 2).unwrap().1,
            rev2_initial,
            "gradient card paint_rev must stay unchanged during margin-top transition"
        );
        assert_eq!(
            engine.full.layout_prep_gen, prep_gen_before,
            "layout_prep_gen must stay unchanged during layout motion ticks"
        );

        // Now trigger margin-top transition on `.clipped` (`clip-path: inset(0px) margin-box`) ->
        // `paint_needs_margin` is true so paint MUST recompute and update `paint_rev`!
        engine.set_now_ms(2000.0);
        engine.upsert_node(
            1,
            3,
            1,
            ComponentKind::CssView as u32,
            "clipped",
            &[("data-open", "1")],
            &[],
        );
        engine.commit(1, |_| {});
        layout_pass(&mut engine);
        engine.motion_tick(2200.0, |_, _| {}, |_| {});
        layout_pass(&mut engine);

        assert!(
            engine.get_paint_bytes(1, 3).unwrap().1 > rev3_initial,
            "clip-path: margin-box must recompute and bump paint_rev when margin changes"
        );
    }

    #[test]
    fn surface_point_scale_is_per_surface_and_resets_on_env_scale_change() {
        let mut engine = NucRnEngine::new();
        let mut env = NucRnEnvironment {
            scale: 2.0,
            ..NucRnEnvironment::default()
        };
        engine.set_environment(env);

        engine.full.set_surface_point_scale(1, 3.0);
        engine.full.set_surface_point_scale(2, 2.625);
        assert_eq!(engine.full.effective_point_scale(1, engine.env.scale), 3.0);
        assert_eq!(engine.full.effective_point_scale(2, engine.env.scale), 2.625);
        assert_eq!(engine.full.effective_point_scale(3, engine.env.scale), 2.0);

        engine.remove_surface(1);
        assert_eq!(engine.full.effective_point_scale(1, engine.env.scale), 2.0);
        assert_eq!(engine.full.effective_point_scale(2, engine.env.scale), 2.625);

        // Changing env.scale clears cached surface scales so stale values never mask new env.scale.
        env.scale = 3.5;
        engine.set_environment(env);
        assert_eq!(engine.full.effective_point_scale(2, engine.env.scale), 3.5);
    }

    #[test]
    fn reparent_bumps_layout_prep_gen() {
        let mut engine = NucRnEngine::new();
        engine.upsert_node(1, 1, 0, ComponentKind::CssView as u32, "", &[], &[]);
        engine.upsert_node(1, 2, 1, ComponentKind::CssView as u32, "", &[], &[]);
        engine.upsert_node(1, 3, 1, ComponentKind::CssView as u32, "", &[], &[]);
        let before = engine.full.layout_prep_gen;
        // Reparent node 3 from parent 1 to parent 2.
        engine.upsert_node(1, 3, 2, ComponentKind::CssView as u32, "", &[], &[]);
        assert!(engine.full.layout_prep_gen > before);
    }

    fn layout_root(engine: &mut NucRnEngine, flags: u32) -> NucRnIslandResult {
        engine
            .layout_island(
                1,
                1,
                f32::NAN,
                f32::NAN,
                100.0,
                f32::INFINITY,
                NUC_RN_SPACE_DEFINITE,
                NUC_RN_SPACE_MAX_CONTENT,
                2.0,
                flags,
                |_, _, _, _, _, _, _| NucRnSize { width: 0.0, height: 0.0 },
                |_| {},
            )
            .expect("island root")
    }

    #[test]
    fn measure_only_after_child_inserts_sees_rebuilt_layout_children() {
        let mut engine = NucRnEngine::new();
        engine
            .set_stylesheet(&compile_rn_full(
                ".col { display: flex; flex-direction: column; width: 100px; } \
                 .item { height: 10px; } .first { order: -1; } .tall { height: 25px; }",
            ))
            .unwrap();
        engine.upsert_node(1, 1, 0, ComponentKind::CssView as u32, "col", &[], &[]);
        engine.upsert_node(1, 2, 1, ComponentKind::CssView as u32, "item first", &[], &[]);
        engine.upsert_node(1, 3, 1, ComponentKind::CssView as u32, "item", &[], &[]);
        engine.set_children(1, 1, &[2, 3]);
        engine.commit(1, |_| {});
        // A real pass prepares the island; `order` gives the root a custom child list.
        assert_eq!(layout_root(&mut engine, NUC_RN_LAYOUT_FLAG_NONE).root_height, 20.0);

        // New children, then a measure pass before any real layout (as `measureContent` runs).
        engine.upsert_node(1, 4, 1, ComponentKind::CssView as u32, "item tall", &[], &[]);
        engine.upsert_node(1, 5, 1, ComponentKind::CssView as u32, "item first", &[], &[]);
        engine.set_children(1, 1, &[2, 3, 4, 5]);
        engine.commit(1, |_| {});
        let measured = layout_root(&mut engine, NUC_RN_LAYOUT_FLAG_MEASURE_ONLY);
        assert_eq!(measured.root_height, 55.0);
        assert_eq!(layout_root(&mut engine, NUC_RN_LAYOUT_FLAG_NONE).root_height, 55.0);
    }

    #[test]
    fn measure_after_uncommitted_removal_sees_rebuilt_layout_children() {
        // A rollback removes nodes and restores child lists without an engine commit before the
        // next `measureContent`, whose `MEASURE_ONLY` pass skips island preparation.
        let mut engine = NucRnEngine::new();
        engine
            .set_stylesheet(&compile_rn_full(
                ".col { display: flex; flex-direction: column; width: 100px; } \
                 .short { height: 10px; } .tall { height: 25px; }",
            ))
            .unwrap();
        engine.upsert_node(1, 1, 0, ComponentKind::CssView as u32, "col", &[], &[]);
        engine.upsert_node(1, 2, 1, ComponentKind::CssView as u32, "short", &[], &[]);
        engine.upsert_node(1, 3, 1, ComponentKind::CssView as u32, "tall", &[], &[]);
        engine.set_children(1, 1, &[2, 3]);
        engine.commit(1, |_| {});
        assert_eq!(layout_root(&mut engine, NUC_RN_LAYOUT_FLAG_NONE).root_height, 35.0);

        engine.remove_node(1, 3);
        engine.set_children(1, 1, &[2]);
        assert_eq!(layout_root(&mut engine, NUC_RN_LAYOUT_FLAG_MEASURE_ONLY).root_height, 10.0);
        assert_eq!(layout_root(&mut engine, NUC_RN_LAYOUT_FLAG_NONE).root_height, 10.0);
    }

    #[test]
    fn commit_leaves_no_deferred_child_lists_without_islands() {
        // Only Yoga views and text: no island is ever laid out by Taffy.
        let mut engine = NucRnEngine::new();
        engine
            .set_stylesheet(&compile_rn_full(".a { padding: 4px; }"))
            .unwrap();
        engine.upsert_node(1, 1, 0, ComponentKind::View as u32, "a", &[], &[]);
        let kids: Vec<i32> = (2..202).collect();
        for &t in &kids {
            engine.upsert_node(1, t, 1, ComponentKind::View as u32, "a", &[], &[]);
            engine.upsert_node(1, t + 1000, t, ComponentKind::Text as u32, "", &[], &[]);
            engine.set_children(1, t, &[t + 1000]);
        }
        engine.set_children(1, 1, &kids);
        engine.commit(1, |_| {});
        for &t in &kids[..100] {
            engine.remove_node(1, t + 1000);
            engine.remove_node(1, t);
        }
        engine.set_children(1, 1, &kids[100..]);
        engine.commit(1, |_| {});
        assert!(engine.full.pending_layout_children.is_empty());
        assert!(engine.full.pending_layout_children_set.is_empty());
    }

    #[test]
    fn layout_children_rebuild_work_is_linear_in_children() {
        const K: i32 = 1000;
        let mut engine = NucRnEngine::new();
        engine
            .set_stylesheet(&compile_rn_full(
                ".col { display: flex; flex-direction: column; width: 100px; } \
                 .item { height: 2px; } .first { order: -1; } .contents { display: contents; } \
                 .item:first-child { height: 4px; } .item:last-child { height: 6px; } \
                 .item:nth-child(2n) { height: 1px; }",
            ))
            .unwrap();
        engine.upsert_node(1, 1, 0, ComponentKind::CssView as u32, "col", &[], &[]);
        let mut kids = Vec::new();
        for i in 0..K {
            let tag = 10 + i;
            let class = if i == K / 2 {
                "contents"
            } else if i % 10 == 0 {
                "item first"
            } else {
                "item"
            };
            engine.upsert_node(1, tag, 1, ComponentKind::CssView as u32, class, &[], &[]);
            kids.push(tag);
        }
        engine.upsert_node(1, 5000, 10 + K / 2, ComponentKind::CssView as u32, "item", &[], &[]);
        engine.upsert_node(1, 5001, 10 + K / 2, ComponentKind::CssView as u32, "item", &[], &[]);
        engine.set_children(1, 10 + K / 2, &[5000, 5001]);
        engine.set_children(1, 1, &kids);
        engine.commit(1, |_| {});
        let inserted = layout_root(&mut engine, NUC_RN_LAYOUT_FLAG_MEASURE_ONLY);
        let visits_insert = engine.full.layout_children_rebuild_visits;
        assert!(
            visits_insert <= 3 * K as u64,
            "inserting {K} children visited {visits_insert} children in rebuilds"
        );
        let real = layout_root(&mut engine, NUC_RN_LAYOUT_FLAG_NONE);
        assert_eq!(inserted.root_height, real.root_height);
        assert!(real.root_height > 0.0);

        for &tag in kids.iter().rev() {
            if tag == 10 + K / 2 {
                engine.remove_node(1, 5001);
                engine.remove_node(1, 5000);
            }
            engine.remove_node(1, tag);
        }
        engine.set_children(1, 1, &[]);
        engine.commit(1, |_| {});
        assert_eq!(layout_root(&mut engine, NUC_RN_LAYOUT_FLAG_MEASURE_ONLY).root_height, 0.0);
        let visits_remove = engine.full.layout_children_rebuild_visits - visits_insert;
        assert!(
            visits_remove <= 3 * K as u64,
            "removing {K} children visited {visits_remove} children in rebuilds"
        );
    }

    fn island_frames(engine: &mut NucRnEngine) -> Vec<(i32, f32, f32, f32, f32)> {
        let mut frames = Vec::new();
        engine
            .layout_island(
                1,
                1,
                f32::NAN,
                f32::NAN,
                300.0,
                f32::INFINITY,
                NUC_RN_SPACE_DEFINITE,
                NUC_RN_SPACE_MAX_CONTENT,
                2.0,
                NUC_RN_LAYOUT_FLAG_NONE,
                |_, _, _, _, _, _, _| NucRnSize { width: 50.0, height: 20.0 },
                |f| frames.push((f.tag, f.x, f.y, f.width, f.height)),
            )
            .expect("island root");
        frames.sort_by_key(|f| f.0);
        frames
    }

    fn has_full(engine: &NucRnEngine, tag: i32) -> bool {
        let idx = engine.tree.get_idx(1, tag).expect("node");
        engine.tree.node(idx).full.is_some()
    }

    fn is_passthrough(engine: &NucRnEngine, tag: i32) -> bool {
        engine
            .get_css_view_meta(1, tag)
            .is_some_and(|m| (m.flags & NUC_RN_CSS_VIEW_FLAG_YOGA_PASSTHROUGH) != 0)
    }

    const PASSTHROUGH_CSS: &str = "* { box-sizing: border-box; } \
         .card { display: flex; width: 200px; padding: 4px; background-color: #ffffff; } \
         .label { margin: 6px; flex-grow: 1; } .chip { width: 20px; height: 10px; }";

    #[test]
    fn foreign_child_of_yoga_passthrough_gets_taffy_data_only_once_laid_out_by_taffy() {
        let bytes = compile_rn_full(PASSTHROUGH_CSS);
        let mut engine = NucRnEngine::new();
        engine.set_stylesheet(&bytes).unwrap();
        engine.upsert_node(1, 10, 0, ComponentKind::View as u32, "", &[], &[]);
        engine.upsert_node(1, 1, 10, ComponentKind::CssView as u32, "card", &[], &[]);
        engine.upsert_node(1, 2, 1, ComponentKind::Text as u32, "label", &[], &[]);
        engine.set_children(1, 1, &[2]);
        let mut label_patch = None;
        engine.commit(1, |p| {
            if p.tag == 2 {
                label_patch = Some((p.present_layout_mask, p.margin_top, p.flex_grow));
            }
        });
        assert!(is_passthrough(&engine, 1));
        assert!(!has_full(&engine, 2), "Yoga lays the card out: its <Text> needs no Taffy data");
        // The <Text>'s own CSS still reaches the host as a Yoga patch.
        let (mask, margin_top, grow) = label_patch.expect("label patch");
        assert_ne!(mask & NUC_RN_LAYOUT_MARGIN_TOP, 0);
        assert_ne!(mask & NUC_RN_LAYOUT_FLEX_GROW, 0);
        assert_eq!((margin_top.unit, margin_top.value), (NUC_RN_DIM_PT, 6.0));
        assert_eq!(grow, 1.0);

        // A second child flips the card to Taffy: the <Text> is re-resolved with Taffy data and lays
        // out exactly as in a card that was on Taffy from the start.
        engine.upsert_node(1, 3, 1, ComponentKind::CssView as u32, "chip", &[], &[]);
        engine.set_children(1, 1, &[2, 3]);
        engine.commit(1, |_| {});
        assert!(!is_passthrough(&engine, 1));
        assert!(has_full(&engine, 2));
        let flipped = island_frames(&mut engine);

        let mut reference = NucRnEngine::new();
        reference.set_stylesheet(&bytes).unwrap();
        reference.upsert_node(1, 10, 0, ComponentKind::View as u32, "", &[], &[]);
        reference.upsert_node(1, 1, 10, ComponentKind::CssView as u32, "card", &[], &[]);
        reference.upsert_node(1, 2, 1, ComponentKind::Text as u32, "label", &[], &[]);
        reference.upsert_node(1, 3, 1, ComponentKind::CssView as u32, "chip", &[], &[]);
        reference.set_children(1, 1, &[2, 3]);
        reference.commit(1, |_| {});
        assert_eq!(flipped, island_frames(&mut reference));
        let label = flipped.iter().find(|f| f.0 == 2).unwrap();
        assert_eq!((label.1, label.2), (10.0, 10.0), "padding 4 + margin 6");

        // Back to a single <Text>: passthrough again, and the card's paint is unchanged.
        engine.remove_node(1, 3);
        engine.set_children(1, 1, &[2]);
        engine.commit(1, |_| {});
        assert!(is_passthrough(&engine, 1));
        let meta = engine.get_css_view_meta(1, 1).unwrap();
        assert_ne!(meta.flags & NUC_RN_CSS_VIEW_FLAG_NATIVE_PAINT, 0);

        // Removed and re-inserted under the passthrough card: no Taffy data again.
        engine.remove_node(1, 2);
        engine.upsert_node(1, 4, 1, ComponentKind::Text as u32, "label", &[], &[]);
        engine.set_children(1, 1, &[4]);
        engine.commit(1, |_| {});
        assert!(is_passthrough(&engine, 1));
        assert!(!has_full(&engine, 4));
    }

    #[test]
    fn inline_layout_of_yoga_passthrough_child_survives_flip_to_taffy() {
        let mut engine = NucRnEngine::new();
        engine.set_stylesheet(&compile_rn_full(PASSTHROUGH_CSS)).unwrap();
        engine.upsert_node(1, 10, 0, ComponentKind::View as u32, "", &[], &[]);
        engine.upsert_node(1, 1, 10, ComponentKind::CssView as u32, "card", &[], &[]);
        engine.upsert_node(1, 2, 1, ComponentKind::Text as u32, "label", &[], &[]);
        engine.set_children(1, 1, &[2]);
        let tall = NucRnInlineLayout {
            layout_mask: NUC_RN_LAYOUT_HEIGHT,
            height: NucRnDim::pt(30.0),
            ..Default::default()
        };
        assert_eq!(engine.set_inline_layout(1, 2, Some(tall)), 1);
        engine.commit(1, |_| {});
        assert!(is_passthrough(&engine, 1));

        engine.upsert_node(1, 3, 1, ComponentKind::CssView as u32, "chip", &[], &[]);
        engine.set_children(1, 1, &[2, 3]);
        engine.commit(1, |_| {});
        assert!(!is_passthrough(&engine, 1));
        let frames = island_frames(&mut engine);
        let label = frames.iter().find(|f| f.0 == 2).unwrap();
        assert_eq!(label.4, 30.0, "inline height set while passthrough applies under Taffy");
    }
}
