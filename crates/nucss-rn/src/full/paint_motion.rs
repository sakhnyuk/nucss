//! Pull-mode `CssPaint` wire encoding, `CssMotion` wire encoding, and smart `FormsView`
//! (`needs_view`) computation for `CssView` nodes under `--features full`.
//!
//! Zero `unsafe` code, zero `thread_local!` state.

use std::sync::Arc;

use css_match::MatchTree;
use css_motion::animations::ResolvedFrame;
use css_motion::{Decision, Record};
use css_paint::{BoxNeeds, Geom, Inherited, NodeKind, Paint, PaintEnv, StyleValue};
use css_schema::{LineStyle, Style as Decl, StyleKind, StyleProp};
use css_values::Lens;
use css_vars::Vars;
use taffy::CoreStyle;

use crate::engine::NucRnEngine;
use crate::full::{
    FULL_RESET_SKIP_WINDOW_SECS, FULL_TIME_EPS, FullDueEvent, FullNodeData, FullNodeMotion,
};
use crate::node::{ComponentKind, NO_NODE, NodeFlags};
use crate::patch::*;
use crate::resolve::{self, ResolveCtx};

/// Wake schedule produced by `CssView` discrete holds, motion events, and frame-stepped layout
/// transitions under `--features full`.
#[derive(Clone, Copy, Debug)]
pub(crate) enum FullMotionWake {
    None,
    Once { wake_ms: f64, active_nodes: u32 },
    Continuous { active_nodes: u32 },
}

/// Borrowed resolution inputs for [`NucRnEngine::update_css_view_commit_paint_motion`].
pub(crate) struct CommitPaintCtx<'a> {
    pub decls: &'a [Decl],
    pub visual_props: &'a [(StyleProp, StyleValue)],
    pub box_needs: BoxNeeds,
    pub node_lens: Lens,
    pub used_dark: bool,
    pub rtl: bool,
    pub declared_motion: Option<Arc<css_motion::Declared>>,
    pub has_starting: bool,
    pub anim_decls: Box<[Decl]>,
    pub watched_states: u32,
    pub parent_inherited: &'a Inherited,
    pub parent_vars: Option<&'a Vars>,
    pub parent_em: f32,
    pub base_lens: &'a Lens,
}

/// Returns `true` iff any declaration requires `CssPaint` for corner radii (percentage/elliptical
/// `Radius`, `RadiusCalc`, or non-round `CornerShape`). Fixed circular length radii
/// (`Decl::Border*Radius(Length)`) are natively clamped and drawn by RN `ViewProps`.
pub(crate) fn has_non_native_radius_decl(decls: &[Decl]) -> bool {
    decls.iter().any(|d| {
        matches!(
            d,
            Decl::Radius(_, _, _) | Decl::RadiusCalc(_, _, _) | Decl::CornerShape(_)
        )
    })
}

/// Classifies whether a `CssView`'s resolved visual state can be rendered natively by React
/// Native's stock `ViewProps` (zero `paint_bytes`, zero `CssPaint` host allocation) with exact
/// visual parity.
#[allow(clippy::too_many_arguments)]
pub(crate) fn can_native_paint(
    decls: &[Decl],
    list: &[(StyleProp, StyleValue)],
    box_needs: BoxNeeds,
    has_motion_decl: bool,
    has_live_motion: bool,
    reads_containers: bool,
    yoga_passthrough: bool,
    declared_overflow: taffy::Point<taffy::Overflow>,
) -> bool {
    if has_motion_decl || has_live_motion || reads_containers {
        return false;
    }
    match box_needs {
        BoxNeeds::Nothing => {}
        BoxNeeds::Radii => {
            if has_non_native_radius_decl(decls) {
                return false;
            }
        }
        BoxNeeds::All => return false,
    }
    for (prop, val) in list {
        let ok = match prop {
            StyleProp::BackgroundColor => {
                matches!(val, StyleValue::Rgba { .. })
            }
            StyleProp::Opacity => matches!(val, StyleValue::Number(_)),
            StyleProp::BorderTopLeftRadius
            | StyleProp::BorderTopRightRadius
            | StyleProp::BorderBottomRightRadius
            | StyleProp::BorderBottomLeftRadius => match val {
                StyleValue::Number(_) => true,
                StyleValue::Pair(x, y) => (x - y).abs() < 1e-4,
                _ => false,
            },
            StyleProp::BorderTopWidth
            | StyleProp::BorderRightWidth
            | StyleProp::BorderBottomWidth
            | StyleProp::BorderLeftWidth => {
                yoga_passthrough && matches!(val, StyleValue::Number(_))
            }
            StyleProp::BorderTopColor
            | StyleProp::BorderRightColor
            | StyleProp::BorderBottomColor
            | StyleProp::BorderLeftColor => {
                yoga_passthrough && matches!(val, StyleValue::Rgba { .. })
            }
            StyleProp::BorderTopStyle
            | StyleProp::BorderRightStyle
            | StyleProp::BorderBottomStyle
            | StyleProp::BorderLeftStyle => {
                yoga_passthrough && matches!(val, StyleValue::Keyword(c) if *c == LineStyle::Solid.code())
            }
            StyleProp::OverflowX | StyleProp::OverflowY => {
                yoga_passthrough
                    && declared_overflow.x == declared_overflow.y
                    && !matches!(declared_overflow.x, taffy::Overflow::Clip)
            }
            StyleProp::BackfaceVisibility => matches!(val, StyleValue::Keyword(_)),
            _ => false,
        };
        if !ok {
            return false;
        }
    }
    true
}

/// Computes whether a `CssView` requires a backing native view (`FormsView = true`) or can be
/// safely flattened by Fabric (`FormsView = false`).
pub(crate) fn compute_needs_view(
    full: &FullNodeData,
    watched_states: u32,
    has_motion: bool,
) -> bool {
    if full.facts.contents {
        return false;
    }
    if !full.paint_list.is_empty() || full.paint_box_needs != BoxNeeds::Nothing {
        return true;
    }
    if full
        .inline_layout
        .as_deref()
        .is_some_and(|il| il.visual_mask != 0)
    {
        return true;
    }
    if full.facts.declared_overflow.x != taffy::Overflow::Visible
        || full.facts.declared_overflow.y != taffy::Overflow::Visible
    {
        return true;
    }
    if full.facts.z_index.is_some() {
        return true;
    }
    if (watched_states & (NUC_RN_STATE_ACTIVE | NUC_RN_STATE_FOCUS | NUC_RN_STATE_HOVER)) != 0 {
        return true;
    }
    has_motion || full.motion.is_some()
}

/// Encodes a self-contained `CssPaint` wire snapshot for Fabric `ConcreteState`:
/// every active `(StyleProp, StyleValue)` in `paint_list` PLUS `(prop, StyleValue::Null)` for any
/// property in `ever_painted` that is no longer present, merged in ascending `StyleProp::code()`
/// order.
///
/// When `skip_box_nulls` is true (pre-layout mount when `paint_geom` is still `None`), box-dependent
/// properties (`p.follows_frame()`) are not emitted as `StyleValue::Null` so gradients and radii
/// never flash to null before the first `finalize_island_paint_and_motion`.
///
/// Updates `full.paint_bytes` and increments `full.paint_rev` ONLY when the encoded bytes
/// actually changed. Returns `true` if `paint_rev` was bumped.
pub(crate) fn encode_paint_snapshot(full: &mut FullNodeData, skip_box_nulls: bool) -> bool {
    // Record any newly seen properties in `ever_painted_props` (sorted & deduped by code).
    for (p, _) in &full.paint_list {
        let code = p.code();
        if let Err(pos) = full
            .ever_painted_props
            .binary_search_by_key(&code, |e| e.code())
        {
            full.ever_painted_props.insert(pos, *p);
        }
    }

    if full.ever_painted_props.is_empty() && full.paint_list.is_empty() {
        if full.paint_bytes.is_empty() {
            return false;
        }
        full.paint_bytes.clear();
        full.paint_rev += 1;
        return true;
    }

    // Merge `paint_list` (sorted by code) with `ever_painted_props` (sorted by code).
    let mut merged: Vec<(StyleProp, StyleValue)> =
        Vec::with_capacity(full.ever_painted_props.len().max(full.paint_list.len()));
    let (mut i, mut j) = (0usize, 0usize);
    while i < full.paint_list.len() || j < full.ever_painted_props.len() {
        match (full.paint_list.get(i), full.ever_painted_props.get(j)) {
            (Some((p, v)), Some(ep)) if p.code() == ep.code() => {
                merged.push((*p, v.clone()));
                i += 1;
                j += 1;
            }
            (Some((p, v)), Some(ep)) if p.code() < ep.code() => {
                merged.push((*p, v.clone()));
                i += 1;
            }
            (Some((p, v)), None) => {
                merged.push((*p, v.clone()));
                i += 1;
            }
            (_, Some(ep)) => {
                if !skip_box_nulls || !ep.follows_frame() {
                    merged.push((*ep, StyleValue::Null));
                }
                j += 1;
            }
            (None, None) => break,
        }
    }

    let mut next_bytes = Vec::new();
    css_paint::wire::encode_into(&merged, &mut next_bytes);

    if next_bytes == full.paint_bytes {
        return false;
    }
    full.paint_bytes = next_bytes;
    full.paint_rev += 1;
    true
}

/// Filters out non-`!important` CSS visual properties overridden by React Native inline `style`
/// (indicated by `inline.visual_mask` and border-width / overflow bits in `inline.layout_mask`)
/// so inline RN `style` beats normal CSS while `!important` CSS beats inline `style`.
pub(crate) fn filter_inline_visual_props(
    list: &mut Vec<(StyleProp, StyleValue)>,
    inline: Option<&NucRnInlineLayout>,
    imp_layout_mask: u64,
    imp_visual_mask: u64,
) {
    let Some(il) = inline else {
        return;
    };
    let sup_v = il.visual_mask & !imp_visual_mask;
    let sup_l = il.layout_mask & !imp_layout_mask;
    if (sup_v | sup_l) == 0 {
        return;
    }
    list.retain(|(prop, _)| {
        let suppressed = match prop {
            StyleProp::BackgroundColor => (sup_v & NUC_RN_VISUAL_BACKGROUND_COLOR) != 0,
            StyleProp::BorderTopColor => (sup_v & NUC_RN_VISUAL_BORDER_TOP_COLOR) != 0,
            StyleProp::BorderRightColor => (sup_v & NUC_RN_VISUAL_BORDER_RIGHT_COLOR) != 0,
            StyleProp::BorderBottomColor => (sup_v & NUC_RN_VISUAL_BORDER_BOTTOM_COLOR) != 0,
            StyleProp::BorderLeftColor => (sup_v & NUC_RN_VISUAL_BORDER_LEFT_COLOR) != 0,
            StyleProp::BorderTopStyle
            | StyleProp::BorderRightStyle
            | StyleProp::BorderBottomStyle
            | StyleProp::BorderLeftStyle => (sup_v & NUC_RN_VISUAL_BORDER_STYLE) != 0,
            StyleProp::BorderTopLeftRadius => (sup_v & NUC_RN_VISUAL_BORDER_TOP_LEFT_RADIUS) != 0,
            StyleProp::BorderTopRightRadius => {
                (sup_v & NUC_RN_VISUAL_BORDER_TOP_RIGHT_RADIUS) != 0
            }
            StyleProp::BorderBottomRightRadius => {
                (sup_v & NUC_RN_VISUAL_BORDER_BOTTOM_RIGHT_RADIUS) != 0
            }
            StyleProp::BorderBottomLeftRadius => {
                (sup_v & NUC_RN_VISUAL_BORDER_BOTTOM_LEFT_RADIUS) != 0
            }
            StyleProp::Opacity => (sup_v & NUC_RN_VISUAL_OPACITY) != 0,
            StyleProp::Transform
            | StyleProp::Translate
            | StyleProp::Rotate
            | StyleProp::Scale
            | StyleProp::Perspective => (sup_v & NUC_RN_VISUAL_TRANSFORM) != 0,
            StyleProp::TransformOrigin => (sup_v & NUC_RN_VISUAL_TRANSFORM_ORIGIN) != 0,
            StyleProp::BoxShadow => (sup_v & NUC_RN_VISUAL_BOX_SHADOW) != 0,
            StyleProp::Filter => (sup_v & NUC_RN_VISUAL_FILTER) != 0,
            StyleProp::PointerEvents => (sup_v & NUC_RN_VISUAL_POINTER_EVENTS) != 0,
            StyleProp::BackfaceVisibility => (sup_v & NUC_RN_VISUAL_BACKFACE_VISIBILITY) != 0,
            StyleProp::OutlineColor => (sup_v & NUC_RN_VISUAL_OUTLINE_COLOR) != 0,
            StyleProp::OutlineWidth => (sup_v & NUC_RN_VISUAL_OUTLINE_WIDTH) != 0,
            StyleProp::OutlineStyle => (sup_v & NUC_RN_VISUAL_OUTLINE_STYLE) != 0,
            StyleProp::OutlineOffset => (sup_v & NUC_RN_VISUAL_OUTLINE_OFFSET) != 0,
            StyleProp::ObjectFit => (sup_v & NUC_RN_VISUAL_OBJECT_FIT) != 0,
            StyleProp::Visibility => (sup_v & NUC_RN_VISUAL_VISIBILITY) != 0,
            StyleProp::MixBlendMode => (sup_v & NUC_RN_VISUAL_MIX_BLEND_MODE) != 0,
            StyleProp::BorderTopWidth => (sup_l & NUC_RN_LAYOUT_BORDER_TOP_WIDTH) != 0,
            StyleProp::BorderRightWidth => (sup_l & NUC_RN_LAYOUT_BORDER_RIGHT_WIDTH) != 0,
            StyleProp::BorderBottomWidth => (sup_l & NUC_RN_LAYOUT_BORDER_BOTTOM_WIDTH) != 0,
            StyleProp::BorderLeftWidth => (sup_l & NUC_RN_LAYOUT_BORDER_LEFT_WIDTH) != 0,
            StyleProp::OverflowX | StyleProp::OverflowY => (sup_l & NUC_RN_LAYOUT_OVERFLOW) != 0,
            _ => false,
        };
        !suppressed
    });
}

/// Replaces any properties currently held by a discrete transition with their held `old_value`
/// so the host keeps displaying the pre-flip value until `flip_at_s` arrives in `motion_tick`.
fn apply_held_filter(
    list: &mut Vec<(StyleProp, StyleValue)>,
    held: &[(StyleProp, StyleValue, StyleValue, f64)],
) {
    if held.is_empty() {
        return;
    }
    for (hp, old_v, _, _) in held {
        list.retain(|(p, _)| p != hp);
        if *old_v != StyleValue::Null {
            list.push((*hp, old_v.clone()));
        }
    }
    list.sort_by_key(|(p, _)| p.code());
}

fn register_transition_props(ever_painted_props: &mut Vec<StyleProp>, records: &[Record]) {
    for record in records {
        if let Record::Transition(t) = record {
            let prop = t.style;
            let code = prop.code();
            if let Err(pos) = ever_painted_props.binary_search_by_key(&code, |e| e.code()) {
                ever_painted_props.insert(pos, prop);
            }
        }
    }
}

fn encode_pending_motion(pending: &[(u64, Record)]) -> Vec<u8> {
    if pending.is_empty() {
        return Vec::new();
    }
    let recs: Vec<Record> = pending.iter().map(|(_, r)| r.clone()).collect();
    css_motion::wire::encode(&recs)
}

/// Appends/coalesces newly generated motion records tagged with the bumped `motion_rev` into
/// `full.pending_motion_records`, re-encodes `full.motion_bytes`, and bumps `full.motion_rev`.
/// Records accumulate across `commit()` and `layout_island()` until `nuc_rn_ack_motion(acked_rev)`
/// prunes entries with `rev <= acked_rev`.
fn push_motion_records(full: &mut FullNodeData, new_records: Vec<Record>) {
    if new_records.is_empty() {
        return;
    }
    full.motion_rev += 1;
    let rev = full.motion_rev;
    for rec in new_records {
        match &rec {
            Record::Transition(t) => {
                let prop = t.style;
                full.pending_motion_records
                    .retain(|(_, existing)| match existing {
                        Record::Transition(et) => et.style != prop,
                        Record::Cancel(ep) => *ep != prop,
                        _ => true,
                    });
                full.pending_motion_records.push((rev, rec));
            }
            Record::Cancel(prop) => {
                let prop = *prop;
                full.pending_motion_records
                    .retain(|(_, existing)| match existing {
                        Record::Transition(et) => et.style != prop,
                        Record::Cancel(ep) => *ep != prop,
                        _ => true,
                    });
                full.pending_motion_records.push((rev, rec));
            }
            Record::Animations(_) => {
                full.pending_motion_records
                    .retain(|(_, existing)| !matches!(existing, Record::Animations(_)));
                full.pending_motion_records.push((rev, rec));
            }
        }
    }
    full.motion_bytes = encode_pending_motion(&full.pending_motion_records);
}

/// Builds a `css_paint::Geom` from a laid-out `FullNodeData` and physical `point_scale`.
///
/// Only populates `Geom::margin` when the node's paint declarations reference `clip-path: margin-box`
/// (or active `@keyframes` could animate `clip-path`), preventing layout-only `margin` transitions
/// from invalidating `paint_geom` and recomputing gradients/shadows on every frame.
pub(crate) fn geom_of_full(full: &FullNodeData, point_scale: f32) -> Geom {
    let l = &full.layout;
    let ov = full.layout_style.overflow();
    let needs_margin = full.paint_needs_margin
        || full
            .motion
            .as_deref()
            .is_some_and(|m| !m.animations.is_empty());
    let margin = if needs_margin {
        [l.margin.top, l.margin.right, l.margin.bottom, l.margin.left]
    } else {
        [0.0; 4]
    };
    Geom {
        size: (l.size.width, l.size.height),
        border: [l.border.top, l.border.right, l.border.bottom, l.border.left],
        padding: [
            l.padding.top,
            l.padding.right,
            l.padding.bottom,
            l.padding.left,
        ],
        margin,
        clips: !matches!(ov.x, taffy::Overflow::Visible)
            || !matches!(ov.y, taffy::Overflow::Visible),
        scale: point_scale,
    }
}

/// Resolves `@keyframes` rules in `sheet` into `css_motion::wire::Animation` records for a
/// `CssView` node using `css_paint::compute` / `css_paint::compute_in_box`.
#[allow(clippy::too_many_arguments)]
fn build_css_view_animations(
    sheet: &css_schema::StyleSheet,
    media_bits: &[bool],
    items: &[css_motion::AnimationItem],
    running: &[css_motion::animations::Running],
    node_decls: &[Decl],
    paint_list: &[(StyleProp, StyleValue)],
    vars: &Vars,
    parent_inherited: &Inherited,
    lens: &Lens,
    used_dark: bool,
    rtl: bool,
    paint: Option<&Paint<'_>>,
    now_s: f64,
) -> (Vec<css_motion::Animation>, Vec<f32>) {
    let holds = |m: u16| media_bits.get(usize::from(m)).copied().unwrap_or(false);
    let mut out = Vec::new();
    let mut elapsed_ms = Vec::new();

    for (item, run) in items.iter().zip(running) {
        let Some((_, rule)) = sheet
            .keyframes
            .iter()
            .enumerate()
            .filter(|(_, k)| k.name == item.name && k.media.is_none_or(holds))
            .max_by_key(|(i, k)| (k.layer.map_or(u32::MAX, u32::from), *i))
        else {
            continue;
        };

        let mut frames: Vec<ResolvedFrame> = Vec::new();
        let paint_env = PaintEnv { lens: *lens };

        for block in &rule.frames {
            let own_raw: Vec<Decl> = block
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
            let own = css_vars::resolve_with_dir(&own_raw, vars, used_dark, rtl)
                .decls
                .into_owned();

            let easing = own.iter().rev().find_map(|d| match d {
                Decl::AnimationTimingFunction(list) => list.first().cloned(),
                _ => None,
            });

            let mut frame_props: Vec<StyleProp> = Vec::new();
            for d in &own {
                let p = d.prop();
                if matches!(p.kind(), StyleKind::Transition | StyleKind::Motion)
                    || matches!(d, Decl::Wide(..))
                    || css_motion::interp::is_layout(p)
                    || css_motion::interp::is_metric(p)
                {
                    continue;
                }
                if !frame_props.contains(&p) {
                    frame_props.push(p);
                }
            }
            if frame_props.is_empty() {
                continue;
            }

            let mut combined = Vec::with_capacity(node_decls.len() + own.len());
            combined.extend_from_slice(node_decls);
            combined.extend_from_slice(&own);

            let computed = match paint {
                Some(p) => {
                    css_paint::compute_in_box(NodeKind::Box, &combined, parent_inherited, &paint_env, p)
                        .0
                }
                None => css_paint::compute(NodeKind::Box, &combined, parent_inherited, &paint_env).0,
            };

            let values: Vec<(StyleProp, StyleValue)> = computed
                .into_iter()
                .filter(|(p, _)| frame_props.contains(p))
                .collect();

            if values.is_empty() {
                continue;
            }

            for &offset in &block.offsets {
                frames.push(ResolvedFrame {
                    offset,
                    easing: easing.clone(),
                    values: values.clone(),
                });
            }
        }

        let mut tracks = css_motion::animations::tracks(&frames, &item.easing);
        if tracks.is_empty() {
            continue;
        }

        if item.composition != css_schema::motion::Composition::Replace {
            for track in &mut tracks {
                let base = paint_list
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

        elapsed_ms.push((run.elapsed(now_s) * 1000.0) as f32);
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
            curve: css_motion::segment_curve(&item.easing),
            tracks,
        });
    }

    (out, elapsed_ms)
}

impl NucRnEngine {
    /// Updates a `CssView`'s pull `paint_bytes`, pull `motion_bytes`, and `needs_view` during
    /// `commit()` (`apply_full_resolution`).
    pub(crate) fn update_css_view_commit_paint_motion(
        &mut self,
        idx: u32,
        ctx: CommitPaintCtx<'_>,
    ) -> bool {
        let now_s = self.motion.now_s();
        let has_motion_decl = ctx.declared_motion.is_some() || ctx.has_starting;

        // Evaluate `@starting-style` declarations if this is a newly rendered CssView with `@starting-style`.
        let is_first_styled = self
            .tree
            .node(idx)
            .full
            .as_deref()
            .and_then(|f| f.motion.as_deref())
            .is_none_or(|m| !m.first_styled)
            && self
                .tree
                .node(idx)
                .full
                .as_deref()
                .is_none_or(|f| !f.has_mounted_layout && f.paint_rev == 0);

        let starting_decls: Box<[Decl]> = if ctx.has_starting && is_first_styled {
            let parent_idx = self.tree.node(idx).parent;
            let parent_container = if parent_idx != NO_NODE {
                self.tree
                    .node(parent_idx)
                    .full
                    .as_deref()
                    .map_or((css_schema::ContainerType::Normal, &[][..]), |f| {
                        (f.container_type, f.container_names.as_slice())
                    })
            } else {
                (css_schema::ContainerType::Normal, &[][..])
            };
            let cq = if self.full.containers.is_empty() {
                (None, None)
            } else {
                crate::full::container::container_units_for(&self.tree, idx)
            };
            let mut rules = Vec::new();
            if let (Some(sheet), Some(matched)) = (&self.sheet, self.tree.node(idx).matched.as_ref())
            {
                let media_len = sheet.stylesheet().media.len();
                if sheet.stylesheet().containers.is_empty()
                    || !matched.conds.iter().any(|&c| usize::from(c) >= media_len)
                {
                    sheet.applying_into(
                        matched,
                        &self.media_bits,
                        self.tree.states(idx),
                        false,
                        &mut rules,
                    );
                } else {
                    let match_env = self.to_match_env();
                    let has_sized = !self.full.containers.is_empty();
                    let mut held = Vec::new();
                    for &c in &matched.conds {
                        if let Some(ci) = usize::from(c)
                            .checked_sub(media_len)
                            .and_then(|v| u16::try_from(v).ok())
                            && crate::full::container::container_condition_holds(
                                &self.tree, sheet, ci, idx, &match_env, has_sized,
                            )
                        {
                            held.push(ci);
                        }
                    }
                    let bits = sheet.node_bits(&self.media_bits, &held);
                    sheet.applying_into(matched, &bits, self.tree.states(idx), false, &mut rules);
                }
            }
            let node = self.tree.node(idx);
            let sctx = ResolveCtx {
                sheet: self.sheet.as_ref(),
                applying_rules: &rules,
                surface_id: node.surface_id,
                tag: node.tag,
                kind: node.kind,
                dir_attr: node.dir_attr,
                inline_vars: self.tree.node_inline_vars(idx),
                watched_states: ctx.watched_states,
                parent_vars: ctx.parent_vars,
                parent_inherited: ctx.parent_inherited,
                parent_em: ctx.parent_em,
                base_lens: ctx.base_lens,
                font_scale: self.env.font_scale,
                prefers_dark: self.env.dark != 0,
                high_contrast: self.env.high_contrast != 0,
                color_roles: &self.color_roles,
                is_root: false,
                sheet_has_motion: true,
                include_starting: true,
                track_motion_channels: false,
                container_units: cq,
                parent_container,
                want_full: true,
            };
            resolve::resolve_node(&sctx)
                .full
                .map_or_else(Box::default, |s| s.decls)
        } else {
            Box::new([])
        };

        let mut records: Vec<Record> = Vec::new();
        let node_vars = self.tree.node(idx).vars.clone();
        let sheet_ref = self.sheet.as_ref().map(|s| s.stylesheet());
        let images = sheet_ref.map_or(&[][..], |s| s.images.as_slice());
        let next_anim_id = &mut self.full.next_animation_id;
        let media_bits = &self.media_bits;

        let (needs_view, holds_now) = {
            let full = self
                .tree
                .node_mut(idx)
                .full
                .as_deref_mut()
                .expect("CssView has FullNodeData");

            let paint_env = PaintEnv {
                lens: ctx.node_lens,
            };
            let prev_geom = full.paint_geom;
            let (mut new_list, skip_box_nulls, box_ready_in_commit) = match (ctx.box_needs, prev_geom) {
                (BoxNeeds::Nothing, _) => (ctx.visual_props.to_vec(), false, true),
                (BoxNeeds::Radii, Some(geom)) => {
                    full.paint_box_due = false;
                    let list = css_paint::with_radii_for_size(
                        ctx.visual_props,
                        &full.paint_decls,
                        ctx.parent_inherited,
                        &paint_env,
                        geom.size,
                    );
                    (list, false, true)
                }
                (BoxNeeds::All, Some(geom)) => {
                    full.paint_box_due = false;
                    let paint_ctx = Paint { geom, images };
                    let list = css_paint::compute_in_box(
                        NodeKind::Box,
                        &full.paint_decls,
                        ctx.parent_inherited,
                        &paint_env,
                        &paint_ctx,
                    )
                    .0;
                    (list, false, true)
                }
                // First mount before any layout has established `paint_geom`: keep non-box props
                // and defer box-dependent properties & transitions to post-layout `finalize`.
                (_, None) => (ctx.visual_props.to_vec(), true, false),
            };
            filter_inline_visual_props(
                &mut new_list,
                full.inline_layout.as_deref(),
                full.important_layout_mask,
                full.important_visual_mask,
            );

            // Defer first-mount motion when box geometry is not yet known OR when the node reads
            // `@container` / `cq*` and has not completed its first layout pass yet (prevents
            // spurious transitions on mount when `@container` resolves on the first layout).
            let defer_motion =
                !box_ready_in_commit || (full.reads_containers && !full.has_mounted_layout);
            let had_motion = full.motion.is_some();

            if has_motion_decl || had_motion {
                full.native_paint = false;
                let m = full
                    .motion
                    .get_or_insert_with(|| Box::new(FullNodeMotion::default()));
                m.declared = ctx.declared_motion.clone();
                m.hidden = full.facts.hidden;
                m.anim_used_dark = ctx.used_dark;
                m.anim_rtl = ctx.rtl;
                m.anim_vars = node_vars.clone();
                if ctx
                    .declared_motion
                    .as_ref()
                    .is_some_and(|d| !d.animations.is_empty())
                {
                    m.anim_decls = ctx.anim_decls;
                } else {
                    m.anim_decls = Box::new([]);
                }

                if !defer_motion {
                    let prev_list = std::mem::take(&mut m.prev_paint_list);
                    if !m.first_styled {
                        m.first_styled = true;
                        if !starting_decls.is_empty() {
                            let start_list = match (ctx.box_needs, prev_geom) {
                                (BoxNeeds::All, Some(geom)) => {
                                    let paint_ctx = Paint { geom, images };
                                    css_paint::compute_in_box(
                                        NodeKind::Box,
                                        &starting_decls,
                                        ctx.parent_inherited,
                                        &paint_env,
                                        &paint_ctx,
                                    )
                                    .0
                                }
                                (BoxNeeds::Radii, Some(geom)) => {
                                    let base = css_paint::compute(
                                        NodeKind::Box,
                                        &starting_decls,
                                        ctx.parent_inherited,
                                        &paint_env,
                                    )
                                    .0;
                                    css_paint::with_radii_for_size(
                                        &base,
                                        &starting_decls,
                                        ctx.parent_inherited,
                                        &paint_env,
                                        geom.size,
                                    )
                                }
                                _ => css_paint::compute(
                                    NodeKind::Box,
                                    &starting_decls,
                                    ctx.parent_inherited,
                                    &paint_env,
                                )
                                .0,
                            };
                            let decl_arc = m.declared.clone();
                            let decl_ref = decl_arc.as_deref();
                            for (prop, after) in css_paint::diff(&start_list, &new_list) {
                                let before = start_list
                                    .iter()
                                    .find(|(p, _)| *p == prop)
                                    .map_or(&StyleValue::Null, |(_, v)| v);
                                match m.transitions.change(decl_ref, prop, before, &after, now_s) {
                                    Decision::Start(mut t) => {
                                        t.from = Some(before.clone());
                                        records.push(Record::Transition(t));
                                        m.note_transition(prop, None, now_s);
                                    }
                                    Decision::Hold { .. } => m.transitions.forget(prop),
                                    Decision::Jump | Decision::Nothing | Decision::Kept => {}
                                }
                            }
                        }
                    } else if !m.hidden {
                        if m.skip_next_transition && now_s <= m.skip_until {
                            m.skip_next_transition = false;
                            m.held.clear();
                        } else {
                            m.skip_next_transition = false;
                            let changes = css_paint::diff(&prev_list, &new_list);
                            apply_css_view_transitions(
                                m,
                                &prev_list,
                                changes,
                                &mut records,
                                now_s,
                                true,
                            );
                        }
                    } else {
                        m.transitions.prune(now_s);
                        let before_meta: Vec<(StyleProp, Option<(f64, f64)>)> = m
                            .transitions
                            .running
                            .iter()
                            .map(|r| (r.prop, Some((r.created, r.delay))))
                            .collect();
                        for prop in m.transitions.cancel_all() {
                            if !css_motion::interp::engine_steps(prop) {
                                records.push(Record::Cancel(prop));
                            }
                        }
                        for (prop, meta) in before_meta {
                            m.note_transition(prop, meta, now_s);
                        }
                        m.held.clear();
                    }

                    // Keyframe animations
                    let decl_arc = m.declared.clone();
                    let anim_items = match &decl_arc {
                        Some(d) if !m.hidden => &d.animations[..],
                        _ => &[][..],
                    };
                    m.update_animations(anim_items, now_s, next_anim_id);
                    if let Some(ss) = sheet_ref {
                        let empty_vars = Vars::new();
                        let vref = m.anim_vars.as_ref().unwrap_or(&empty_vars);
                        let paint_for_anim = prev_geom.map(|geom| Paint { geom, images });
                        let (mut built, elapsed) = build_css_view_animations(
                            ss,
                            media_bits,
                            anim_items,
                            &m.animations.running,
                            &m.anim_decls,
                            &new_list,
                            vref,
                            ctx.parent_inherited,
                            &ctx.node_lens,
                            ctx.used_dark,
                            ctx.rtl,
                            paint_for_anim.as_ref(),
                            now_s,
                        );
                        if built != m.sent_animations {
                            m.sent_animations = built.clone();
                            for (a, e) in built.iter_mut().zip(elapsed) {
                                a.elapsed = e;
                            }
                            records.push(Record::Animations(built));
                        }
                    }
                    m.prev_paint_list = new_list.clone();
                    m.animations_due = false;
                } else {
                    if !starting_decls.is_empty() {
                        m.starting_decls = starting_decls;
                    }
                    if m.declared
                        .as_ref()
                        .is_some_and(|d| !d.animations.is_empty())
                        || !m.animations.is_empty()
                        || !m.sent_animations.is_empty()
                    {
                        m.animations_due = true;
                    }
                }

                let mut effective_list = new_list;
                apply_held_filter(&mut effective_list, &m.held);
                full.paint_list = effective_list;

                if m.is_empty() && !defer_motion {
                    full.motion = None;
                }
                register_transition_props(&mut full.ever_painted_props, &records);
                encode_paint_snapshot(full, skip_box_nulls);
                push_motion_records(full, records);

                let nv = compute_needs_view(full, ctx.watched_states, has_motion_decl);
                full.needs_view = nv;
                let needs_wake = full.motion.as_deref().is_some_and(|m| m.needs_wake());
                (nv, needs_wake)
            } else {
                let is_native = can_native_paint(
                    ctx.decls,
                    &new_list,
                    ctx.box_needs,
                    has_motion_decl,
                    false,
                    full.reads_containers,
                    full.yoga_passthrough,
                    full.facts.declared_overflow,
                );
                if is_native {
                    let has_visual = !new_list.is_empty() || ctx.box_needs == BoxNeeds::Radii;
                    full.native_paint = true;
                    full.paint_box_needs = BoxNeeds::Nothing;
                    full.paint_box_due = false;
                    if !full.paint_decls.is_empty() {
                        full.paint_decls = Box::new([]);
                    }
                    full.paint_list.clear();
                    full.ever_painted_props.clear();
                    if !full.paint_bytes.is_empty() {
                        full.paint_bytes.clear();
                        full.paint_rev += 1;
                    }
                    let nv = compute_needs_view(full, ctx.watched_states, false) || has_visual;
                    full.needs_view = nv;
                    (nv, false)
                } else {
                    full.native_paint = false;
                    full.paint_list = new_list;
                    register_transition_props(&mut full.ever_painted_props, &records);
                    encode_paint_snapshot(full, skip_box_nulls);
                    push_motion_records(full, records);

                    let nv = compute_needs_view(full, ctx.watched_states, has_motion_decl);
                    full.needs_view = nv;
                    let needs_wake = full.motion.as_deref().is_some_and(|m| m.needs_wake());
                    (nv, needs_wake)
                }
            }
        };

        self.full.sync_holding_registration(idx, holds_now);
        needs_view
    }

    /// Post-layout finalization for every `CssView` in the island rooted at `root_idx`:
    /// resolves `BoxNeeds::Radii` / `BoxNeeds::All` (`linear-gradient`, `conic-gradient`,
    /// `mask-image`, `clip-path`, `%` radii/transforms), finalizes deferred `@container`
    /// restyles once after convergence, updates `paint_bytes`/`paint_rev` only when bytes change,
    /// and accumulates any new `CssMotion` wire records.
    pub(crate) fn finalize_island_paint_and_motion(&mut self, root_idx: u32, point_scale: f32) {
        let now_s = self.motion.now_s();
        let rf = self.root_font_size();
        let root_inh = Inherited::root(rf);

        let mut stack = vec![root_idx];
        while let Some(idx) = stack.pop() {
            let (alive, kind, parent_idx, watched_states) = {
                let n = self.tree.node(idx);
                (
                    n.flags.has(NodeFlags::ALIVE),
                    n.kind,
                    n.parent,
                    u32::from(n.watched_states),
                )
            };
            if !alive || kind != ComponentKind::CssView {
                continue;
            }
            stack.extend_from_slice(&self.tree.node(idx).children);

            let (
                needs_work,
                first_mount,
                geom,
                box_needs,
                was_box_due,
                was_container_restyled,
                anim_due,
            ) = {
                let Some(full) = self.tree.node_mut(idx).full.as_deref_mut() else {
                    continue;
                };
                let first_mount = !full.has_mounted_layout;
                full.has_mounted_layout = true;

                let geom = geom_of_full(full, point_scale);
                let box_due = full.paint_box_needs != BoxNeeds::Nothing
                    && (full.paint_box_due || full.paint_geom != Some(geom));
                let container_restyled = full.container_restyled;
                let anim_due = full.motion.as_deref().is_some_and(|m| {
                    m.animations_due
                        || (full.paint_geom != Some(geom) && !m.animations.is_empty())
                });
                let first_motion_init =
                    first_mount && full.motion.as_deref().is_some_and(|m| !m.first_styled);
                (
                    box_due || container_restyled || anim_due || first_motion_init,
                    first_mount,
                    geom,
                    full.paint_box_needs,
                    full.paint_box_due,
                    container_restyled,
                    anim_due,
                )
            };
            if !needs_work {
                continue;
            }
            #[cfg(test)]
            {
                self.full.paint_recompute_count += 1;
            }

            let parent_inh_arc = if parent_idx != NO_NODE {
                self.tree.node(parent_idx).inherited.clone()
            } else {
                None
            };
            let parent_inh = parent_inh_arc.as_deref().unwrap_or(&root_inh);
            let node_vars = self.tree.node(idx).vars.clone();
            let images = self
                .sheet
                .as_ref()
                .map_or(&[][..], |s| s.stylesheet().images.as_slice());
            let sheet_ref = self.sheet.as_ref().map(|s| s.stylesheet());
            let media_bits = &self.media_bits;
            let next_anim_id = &mut self.full.next_animation_id;

            let (holds_now, new_needs_view) = {
                let full = self
                    .tree
                    .node_mut(idx)
                    .full
                    .as_deref_mut()
                    .expect("CssView has FullNodeData");
                let paint_env = PaintEnv {
                    lens: full.paint_lens,
                };
                let paint_ctx = Paint { geom, images };

                let mut computed_list = match box_needs {
                    BoxNeeds::Nothing => {
                        if was_container_restyled {
                            css_paint::compute(
                                NodeKind::Box,
                                &full.paint_decls,
                                parent_inh,
                                &paint_env,
                            )
                            .0
                        } else if let Some(m) = full.motion.as_deref()
                            && m.holds()
                        {
                            m.prev_paint_list.clone()
                        } else {
                            full.paint_list.clone()
                        }
                    }
                    BoxNeeds::Radii => {
                        if was_container_restyled {
                            let base = css_paint::compute(
                                NodeKind::Box,
                                &full.paint_decls,
                                parent_inh,
                                &paint_env,
                            )
                            .0;
                            css_paint::with_radii_for_size(
                                &base,
                                &full.paint_decls,
                                parent_inh,
                                &paint_env,
                                geom.size,
                            )
                        } else {
                            let base_slice = if let Some(m) = full.motion.as_deref()
                                && m.holds()
                            {
                                m.prev_paint_list.as_slice()
                            } else {
                                full.paint_list.as_slice()
                            };
                            css_paint::with_radii_for_size(
                                base_slice,
                                &full.paint_decls,
                                parent_inh,
                                &paint_env,
                                geom.size,
                            )
                        }
                    }
                    BoxNeeds::All => {
                        css_paint::compute_in_box(
                            NodeKind::Box,
                            &full.paint_decls,
                            parent_inh,
                            &paint_env,
                            &paint_ctx,
                        )
                        .0
                    }
                };
                filter_inline_visual_props(
                    &mut computed_list,
                    full.inline_layout.as_deref(),
                    full.important_layout_mask,
                    full.important_visual_mask,
                );

                full.paint_geom = Some(geom);
                full.paint_box_due = false;
                full.container_restyled = false;
                full.native_paint = false;

                let mut records: Vec<Record> = Vec::new();
                let mut effective_list = computed_list.clone();

                if let Some(m) = full.motion.as_deref_mut() {
                    m.anim_vars = node_vars.clone();
                    let restyled = was_box_due || was_container_restyled || !m.first_styled;
                    if restyled {
                        let prev_list = std::mem::take(&mut m.prev_paint_list);
                        if !m.first_styled || (first_mount && was_container_restyled) {
                            // First mount baseline (including descendants that receive `@container`
                            // values indirectly via `var()` or inheritance before first layout):
                            // record converged baseline without firing spurious transitions (except
                            // explicit `@starting-style`).
                            m.first_styled = true;
                            let starting = std::mem::take(&mut m.starting_decls);
                            if !starting.is_empty() {
                                let start_list = css_paint::compute_in_box(
                                    NodeKind::Box,
                                    &starting,
                                    parent_inh,
                                    &paint_env,
                                    &paint_ctx,
                                )
                                .0;
                                let decl_arc = m.declared.clone();
                                let decl_ref = decl_arc.as_deref();
                                for (prop, after) in css_paint::diff(&start_list, &computed_list) {
                                    let before = start_list
                                        .iter()
                                        .find(|(p, _)| *p == prop)
                                        .map_or(&StyleValue::Null, |(_, v)| v);
                                    match m
                                        .transitions
                                        .change(decl_ref, prop, before, &after, now_s)
                                    {
                                        Decision::Start(mut t) => {
                                            t.from = Some(before.clone());
                                            records.push(Record::Transition(t));
                                            m.note_transition(prop, None, now_s);
                                        }
                                        Decision::Hold { .. } => m.transitions.forget(prop),
                                        Decision::Jump | Decision::Nothing | Decision::Kept => {}
                                    }
                                }
                            }
                        } else if !m.hidden {
                            if m.skip_next_transition && now_s <= m.skip_until {
                                m.skip_next_transition = false;
                                m.held.clear();
                            } else {
                                m.skip_next_transition = false;
                                let changes = css_paint::diff(&prev_list, &computed_list);
                                apply_css_view_transitions(
                                    m,
                                    &prev_list,
                                    changes,
                                    &mut records,
                                    now_s,
                                    true,
                                );
                            }
                        } else {
                            m.transitions.prune(now_s);
                            let before_meta: Vec<(StyleProp, Option<(f64, f64)>)> = m
                                .transitions
                                .running
                                .iter()
                                .map(|r| (r.prop, Some((r.created, r.delay))))
                                .collect();
                            for prop in m.transitions.cancel_all() {
                                if !css_motion::interp::engine_steps(prop) {
                                    records.push(Record::Cancel(prop));
                                }
                            }
                            for (prop, meta) in before_meta {
                                m.note_transition(prop, meta, now_s);
                            }
                            m.held.clear();
                        }
                        m.prev_paint_list = computed_list;
                    }

                    if anim_due {
                        let decl_arc = m.declared.clone();
                        let anim_items = match &decl_arc {
                            Some(d) if !m.hidden => &d.animations[..],
                            _ => &[][..],
                        };
                        m.update_animations(anim_items, now_s, next_anim_id);
                        if let Some(ss) = sheet_ref {
                            let empty_vars = Vars::new();
                            let vref = m.anim_vars.as_ref().unwrap_or(&empty_vars);
                            let (mut built, elapsed) = build_css_view_animations(
                                ss,
                                media_bits,
                                anim_items,
                                &m.animations.running,
                                &m.anim_decls,
                                &effective_list,
                                vref,
                                parent_inh,
                                &full.paint_lens,
                                m.anim_used_dark,
                                m.anim_rtl,
                                Some(&paint_ctx),
                                now_s,
                            );
                            if built != m.sent_animations {
                                m.sent_animations = built.clone();
                                for (a, e) in built.iter_mut().zip(elapsed) {
                                    a.elapsed = e;
                                }
                                records.push(Record::Animations(built));
                            }
                        }
                        m.animations_due = false;
                    }

                    // Apply held discrete-transition filter after finalization too so discrete
                    // properties on `BoxNeeds != Nothing` nodes never jump before flip time.
                    apply_held_filter(&mut effective_list, &m.held);

                    if m.is_empty() {
                        full.motion = None;
                    }
                }

                full.paint_list = effective_list;
                register_transition_props(&mut full.ever_painted_props, &records);
                encode_paint_snapshot(full, false);
                push_motion_records(full, records);

                let has_m = full.motion.is_some();
                let nv = compute_needs_view(full, watched_states, has_m);
                full.needs_view = nv;
                let needs_wake = full.motion.as_deref().is_some_and(|m| m.needs_wake());
                (needs_wake, nv)
            };

            self.full.sync_holding_registration(idx, holds_now);
            if let Some(res) = self.tree.node_mut(idx).resolved.as_deref_mut() {
                if new_needs_view {
                    res.patch.flags |= NUC_RN_PATCH_FLAG_FORMS_VIEW;
                } else {
                    res.patch.flags &= !NUC_RN_PATCH_FLAG_FORMS_VIEW;
                }
            }
        }
    }

    /// Returns `(paint_bytes, paint_rev)` for a `CssView` node, or `None` if absent / not `CssView`.
    pub fn get_paint_bytes(&self, surface_id: i32, tag: i32) -> Option<(&[u8], u64)> {
        let idx = self.tree.get_idx(surface_id, tag)?;
        let node = self.tree.node(idx);
        if node.kind != ComponentKind::CssView {
            return None;
        }
        let full = node.full.as_deref()?;
        Some((full.paint_bytes.as_slice(), full.paint_rev))
    }

    /// Returns `(motion_bytes, motion_rev)` for a `CssView` node, or `None` if absent / not `CssView`.
    pub fn get_motion_bytes(&self, surface_id: i32, tag: i32) -> Option<(&[u8], u64)> {
        let idx = self.tree.get_idx(surface_id, tag)?;
        let node = self.tree.node(idx);
        if node.kind != ComponentKind::CssView {
            return None;
        }
        let full = node.full.as_deref()?;
        Some((full.motion_bytes.as_slice(), full.motion_rev))
    }

    /// Acknowledges that the host has applied `CssMotion` wire records up to `acked_rev` for
    /// `(surface_id, tag)`. Prunes all pending records with `rev <= acked_rev` and re-encodes
    /// `motion_bytes` from any remaining records with `rev > acked_rev` (zero replay), while
    /// preserving `motion_rev`.
    ///
    /// Returns `Some(true)` if any records were pruned or `acked_rev >= motion_rev`,
    /// `Some(false)` if nothing was pruned and newer records remain (e.g. `acked_rev == 0`), or
    /// `None` if `(surface_id, tag)` is absent or not a `CssView`.
    pub fn ack_motion(&mut self, surface_id: i32, tag: i32, acked_rev: u64) -> Option<bool> {
        let idx = self.tree.get_idx(surface_id, tag)?;
        let node = self.tree.node_mut(idx);
        if node.kind != ComponentKind::CssView {
            return None;
        }
        let full = node.full.as_deref_mut()?;
        let before = full.pending_motion_records.len();
        full.pending_motion_records.retain(|(r, _)| *r > acked_rev);
        let pruned = full.pending_motion_records.len() < before;
        if pruned || acked_rev >= full.motion_rev {
            full.motion_bytes = encode_pending_motion(&full.pending_motion_records);
            Some(true)
        } else {
            Some(false)
        }
    }

    /// Registers or clears subscribed CSS motion event bitmask (`NUC_RN_MOTION_EVENT_*`) on a
    /// `CssView` node.
    pub(crate) fn set_full_node_motion_events(&mut self, idx: u32, event_mask: u32) {
        let mask = (event_mask & 0xFF) as u8;
        let now_s = self.motion.now_s();
        let needs_wake = {
            let full = self
                .tree
                .node_mut(idx)
                .full
                .get_or_insert_with(|| Box::new(FullNodeData::default()));
            if mask == 0 {
                if let Some(m) = full.motion.as_deref_mut() {
                    m.events_mask = 0;
                    m.due.clear();
                    let w = m.needs_wake();
                    if m.is_empty() {
                        full.motion = None;
                    }
                    w
                } else {
                    false
                }
            } else {
                let m = full
                    .motion
                    .get_or_insert_with(|| Box::new(FullNodeMotion::default()));
                m.events_mask = mask;
                m.arm_animations(now_s);
                m.needs_wake()
            }
        };
        self.full.sync_holding_registration(idx, needs_wake);
    }

    /// Cancels active transitions/animations on a `CssView` node (used by `resetMotion()`),
    /// emitting native cancel records, snapping held discrete values, and arming the 500ms
    /// skip-next-transition window. Returns `true` if the node was a live `CssView`.
    pub(crate) fn reset_full_node_motion(&mut self, idx: u32, emit_cancel: bool) -> bool {
        if !self.tree.node(idx).flags.has(NodeFlags::ALIVE)
            || self.tree.node(idx).kind != ComponentKind::CssView
        {
            return false;
        }
        let now_s = self.motion.now_s();
        let (needs_wake, snapped_layout) = {
            let full = self
                .tree
                .node_mut(idx)
                .full
                .get_or_insert_with(|| Box::new(FullNodeData::default()));
            let m = full
                .motion
                .get_or_insert_with(|| Box::new(FullNodeMotion::default()));
            let mut records: Vec<Record> = Vec::new();
            let before_tr: Vec<(StyleProp, f64, f64, f64)> = m
                .transitions
                .running
                .iter()
                .map(|r| (r.prop, r.created, r.delay, r.end()))
                .collect();
            for prop in m.transitions.cancel_all() {
                if !css_motion::interp::engine_steps(prop) {
                    records.push(Record::Cancel(prop));
                }
            }
            let prev_anim_running: Vec<(u32, String, f64)> = m
                .animations
                .running
                .iter()
                .map(|r| (r.id, r.name.clone(), r.elapsed(now_s)))
                .collect();
            let prev_anim_meta = std::mem::take(&mut m.anim_meta);
            if !m.animations.running.is_empty() || !m.sent_animations.is_empty() {
                m.animations.running.clear();
                m.sent_animations.clear();
                records.push(Record::Animations(Vec::new()));
            }
            if emit_cancel {
                m.due.retain(|d| d.at <= now_s + FULL_TIME_EPS);
                if (m.events_mask & NUC_RN_MOTION_EVENT_TRANSITION_CANCEL) != 0 {
                    for (prop, created, delay, end) in before_tr {
                        if now_s < end - FULL_TIME_EPS
                            && let Some(name) = prop.name()
                        {
                            m.due.push(FullDueEvent {
                                at: now_s,
                                kind: NUC_RN_MOTION_EVENT_TRANSITION_CANCEL,
                                style: Some(prop),
                                animation: 0,
                                name: name.to_owned(),
                                elapsed: (now_s - created - delay).max(0.0),
                            });
                        }
                    }
                }
                if (m.events_mask & NUC_RN_MOTION_EVENT_ANIMATION_CANCEL) != 0 {
                    for (run_id, run_name, raw_elapsed) in prev_anim_running {
                        let (delay_s, end_s) = prev_anim_meta
                            .iter()
                            .find(|(id, _, _)| *id == run_id)
                            .map_or((0.0, None), |(_, d, e)| (*d, *e));
                        if raw_elapsed >= delay_s - FULL_TIME_EPS
                            && end_s.is_none_or(|e| raw_elapsed < e - FULL_TIME_EPS)
                        {
                            m.due.push(FullDueEvent {
                                at: now_s,
                                kind: NUC_RN_MOTION_EVENT_ANIMATION_CANCEL,
                                style: None,
                                animation: run_id,
                                name: run_name,
                                elapsed: (raw_elapsed - delay_s).max(0.0),
                            });
                        }
                    }
                }
            } else {
                m.due.clear();
            }
            let mut snapped_held = false;
            if !m.held.is_empty() {
                for (p, _old_v, new_v, _) in std::mem::take(&mut m.held) {
                    full.paint_list.retain(|(q, _)| *q != p);
                    if new_v != StyleValue::Null {
                        full.paint_list.push((p, new_v));
                    }
                }
                full.paint_list.sort_by_key(|(p, _)| p.code());
                snapped_held = true;
            }
            let mut snapped_layout = false;
            if let Some(target) = m.layout_target.take()
                && full.layout_style != target
            {
                full.layout_style = target;
                snapped_layout = true;
            }
            if !m.layout_calcs.is_empty() {
                self.full.calcs.release(std::mem::take(&mut m.layout_calcs));
            }
            m.layout_frames = false;
            m.layout_wake = None;
            m.skip_next_transition = true;
            m.skip_until = now_s + FULL_RESET_SKIP_WINDOW_SECS;
            let w = m.needs_wake();
            if snapped_held {
                encode_paint_snapshot(full, false);
            }
            push_motion_records(full, records);
            (w, snapped_layout)
        };
        if snapped_layout {
            super::invalidate_layout_up(&mut self.tree, idx);
        }
        self.full.sync_holding_registration(idx, needs_wake);
        true
    }

    /// Computes wake schedule for `CssView` discrete holds, motion events, and frame-stepped
    /// layout transitions.
    pub(crate) fn full_motion_schedule(&self) -> FullMotionWake {
        let mut continuous = false;
        let mut earliest: Option<f64> = None;
        let mut active: u32 = 0;
        for &idx in &self.full.holding_nodes {
            let Some(m) = self
                .tree
                .node(idx)
                .full
                .as_deref()
                .and_then(|f| f.motion.as_deref())
            else {
                continue;
            };
            if !m.needs_wake() {
                continue;
            }
            active += 1;
            if m.layout_frames {
                continuous = true;
            }
            if let Some(at) = m.layout_wake {
                let ms = at * 1000.0;
                earliest = Some(earliest.map_or(ms, |e| e.min(ms)));
            }
            for (_, _, _, at) in &m.held {
                let ms = *at * 1000.0;
                earliest = Some(earliest.map_or(ms, |e| e.min(ms)));
            }
            for d in &m.due {
                let ms = d.at * 1000.0;
                earliest = Some(earliest.map_or(ms, |e| e.min(ms)));
            }
        }
        if continuous {
            FullMotionWake::Continuous { active_nodes: active }
        } else if let Some(wake_ms) = earliest {
            FullMotionWake::Once {
                wake_ms,
                active_nodes: active,
            }
        } else {
            FullMotionWake::None
        }
    }

    /// Advances due discrete transitions, frame-stepped layout transitions, and scheduled CSS
    /// motion events on `CssView` nodes at `now_ms`, updating `paint_bytes`/`paint_rev` or
    /// `layout_style` + `layout_dirty` when values change and invoking `event_cb` for due
    /// transition/animation events. Returns `(node_idx, frame_flags)` pairs whose host commit is needed.
    pub(crate) fn full_motion_tick<EF>(
        &mut self,
        now_ms: f64,
        event_cb: &mut EF,
    ) -> Vec<(u32, u32)>
    where
        EF: FnMut(&NucRnMotionEvent),
    {
        if self.full.holding_nodes.is_empty() {
            return Vec::new();
        }
        let now_s = now_ms / 1000.0;
        let nodes = self.full.holding_nodes.clone();
        let mut dirty_views = Vec::new();
        for idx in nodes {
            if !self.tree.node(idx).flags.has(NodeFlags::ALIVE) {
                self.full.sync_holding_registration(idx, false);
                continue;
            }
            let (surface_id, tag) = {
                let n = self.tree.node(idx);
                (n.surface_id, n.tag)
            };
            let scale = self.full.effective_point_scale(surface_id, self.env.scale);
            let (needs_wake_after, paint_updated, layout_updated, fired_events) = {
                let Some(full) = self.tree.node_mut(idx).full.as_deref_mut() else {
                    continue;
                };
                let mut flipped: Vec<(StyleProp, StyleValue)> = Vec::new();
                let mut fired: Vec<FullDueEvent> = Vec::new();
                let mut layout_changed = false;
                let wake_after = if let Some(m) = full.motion.as_deref_mut() {
                    m.transitions.prune(now_s);
                    if m.held.iter().any(|(_, _, _, at)| *at <= now_s) {
                        let (ready, later): (Vec<_>, Vec<_>) = std::mem::take(&mut m.held)
                            .into_iter()
                            .partition(|(_, _, _, at)| *at <= now_s);
                        m.held = later;
                        for (p, _old_v, new_v, _) in ready {
                            flipped.push((p, new_v));
                        }
                    }
                    if m.layout_frames
                        || m.layout_wake.is_some_and(|w| w <= now_s + FULL_TIME_EPS)
                    {
                        let any_layout = m
                            .transitions
                            .running
                            .iter()
                            .any(|r| css_motion::interp::is_layout(r.prop));
                        if any_layout
                            && let Some(target) = m.layout_target.as_ref()
                        {
                            let (stepped, step) = super::layout_motion::step_transitions(
                                target,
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
                            m.layout_frames = step.frames;
                            m.layout_wake = step.wake;
                            if full.layout_style != stepped {
                                full.layout_style = stepped;
                                layout_changed = true;
                            }
                        } else {
                            if let Some(target) = m.layout_target.take()
                                && full.layout_style != target
                            {
                                full.layout_style = target;
                                layout_changed = true;
                            }
                            if !m.layout_calcs.is_empty() {
                                self.full.calcs.release(std::mem::take(&mut m.layout_calcs));
                            }
                            m.layout_frames = false;
                            m.layout_wake = None;
                        }
                    }
                    if m.due.iter().any(|d| d.at <= now_s + 1e-6) {
                        let (mut ready, later): (Vec<_>, Vec<_>) = std::mem::take(&mut m.due)
                            .into_iter()
                            .partition(|d| d.at <= now_s + 1e-6);
                        m.due = later;
                        ready.sort_by(|a, b| a.at.total_cmp(&b.at));
                        let rearm_iter = ready
                            .iter()
                            .any(|d| d.kind == NUC_RN_MOTION_EVENT_ANIMATION_ITERATION);
                        fired = ready;
                        if rearm_iter {
                            m.arm_animations(now_s + FULL_TIME_EPS);
                        }
                    }
                    m.needs_wake()
                } else {
                    false
                };
                let mut updated = false;
                if !flipped.is_empty() {
                    for (p, v) in flipped {
                        full.paint_list.retain(|(q, _)| *q != p);
                        if v != StyleValue::Null {
                            full.paint_list.push((p, v));
                        }
                    }
                    full.paint_list.sort_by_key(|(p, _)| p.code());
                    updated = encode_paint_snapshot(full, false);
                }
                (wake_after, updated, layout_changed, fired)
            };
            if layout_updated {
                super::invalidate_layout_up(&mut self.tree, idx);
            }
            self.full.sync_holding_registration(idx, needs_wake_after);
            for d in fired_events {
                let name_bytes = d.name.as_bytes();
                let ev = NucRnMotionEvent {
                    surface_id,
                    tag,
                    kind: d.kind,
                    _pad: [0; 3],
                    name_len: name_bytes.len() as u32,
                    name: name_bytes.as_ptr().cast(),
                    elapsed_time: d.elapsed,
                };
                event_cb(&ev);
            }
            let mut frame_flags = 0u32;
            if paint_updated {
                frame_flags |= NUC_RN_MOTION_FRAME_CSS_VIEW_PAINT;
            }
            if layout_updated {
                frame_flags |= NUC_RN_MOTION_FRAME_CSS_VIEW_LAYOUT;
            }
            if frame_flags != 0 {
                dirty_views.push((idx, frame_flags));
            }
        }
        dirty_views
    }
}

/// Applies `css_motion::Transitions` decisions for a `CssView` style change.
fn apply_css_view_transitions(
    m: &mut FullNodeMotion,
    before_list: &[(StyleProp, StyleValue)],
    changes: Vec<(StyleProp, StyleValue)>,
    records: &mut Vec<Record>,
    now_s: f64,
    whole: bool,
) {
    if changes.is_empty() && m.transitions.running.is_empty() {
        return;
    }
    let decl_arc = m.declared.clone();
    let declared = decl_arc.as_deref();
    let mut changed_props: Vec<StyleProp> = Vec::with_capacity(changes.len());
    m.transitions.prune(now_s);

    for (prop, after) in changes {
        changed_props.push(prop);
        if css_motion::interp::is_metric(prop) || css_motion::interp::is_layout(prop) {
            continue;
        }
        let old = before_list
            .iter()
            .find(|(p, _)| *p == prop)
            .map_or(&StyleValue::Null, |(_, v)| v);
        let before_meta = m.transition_meta(prop);
        let was_running = m.transitions.running.iter().find(|r| r.prop == prop);
        let was_any = was_running.is_some();
        let was_continuous = was_running.is_some_and(|r| !r.discrete);

        match m.transitions.change(declared, prop, old, &after, now_s) {
            Decision::Jump => {
                m.held.retain(|(p, _, _, _)| *p != prop);
                if was_any {
                    records.push(Record::Cancel(prop));
                }
            }
            Decision::Start(t) => {
                m.held.retain(|(p, _, _, _)| *p != prop);
                records.push(Record::Transition(t));
            }
            Decision::Hold { at } => {
                let displayed_old = m
                    .held
                    .iter()
                    .find(|(p, _, _, _)| *p == prop)
                    .map_or_else(|| old.clone(), |(_, prev_old, _, _)| prev_old.clone());
                m.held.retain(|(p, _, _, _)| *p != prop);
                if was_continuous {
                    records.push(Record::Cancel(prop));
                }
                m.held.push((prop, displayed_old, after, at));
            }
            Decision::Nothing => {
                m.held.retain(|(p, _, _, _)| *p != prop);
            }
            Decision::Kept => {}
        }
        m.note_transition(prop, before_meta, now_s);
    }

    if whole {
        changed_props.sort_by_key(|p| p.code());
        let running_meta: Vec<(StyleProp, Option<(f64, f64)>)> = m
            .transitions
            .running
            .iter()
            .map(|r| (r.prop, Some((r.created, r.delay))))
            .collect();
        for (prop, pending) in m.transitions.unmatched(declared, &changed_props, now_s) {
            m.held.retain(|(p, _, _, _)| *p != prop);
            if pending.is_none() && !css_motion::interp::engine_steps(prop) {
                records.push(Record::Cancel(prop));
            }
            let before = running_meta
                .iter()
                .find(|(p, _)| *p == prop)
                .and_then(|(_, meta)| *meta);
            m.note_transition(prop, before, now_s);
        }
    }
}

/// Applies `NUC_RN_PATCH_FLAG_FORMS_VIEW` and `NUC_RN_PATCH_FLAG_HAS_MOTION` to a `CssView`'s
/// `NucRnStylePatch::flags`.
#[inline]
pub(crate) fn apply_css_view_patch_flags(
    patch_flags: &mut u32,
    needs_view: bool,
    has_motion: bool,
) {
    if needs_view {
        *patch_flags |= NUC_RN_PATCH_FLAG_FORMS_VIEW;
    } else {
        *patch_flags &= !NUC_RN_PATCH_FLAG_FORMS_VIEW;
    }
    if has_motion {
        *patch_flags |= NUC_RN_PATCH_FLAG_HAS_MOTION | NUC_RN_PATCH_FLAG_NEEDS_NON_COLLAPSABLE;
    }
}
