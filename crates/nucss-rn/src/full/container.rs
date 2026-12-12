//! `@container` size/style query evaluation, `cq*` units, and multi-pass island restyling.

use std::sync::Arc;

use css_match::{Env as MatchEnv, MatchTree, Sheet};
use css_paint::Inherited;
use css_schema::ContainerType;
use css_values::Lens;
use css_vars::Vars;

use crate::engine::NucRnEngine;
use crate::full::{invalidate_layout_up, wants_full_resolution};
use crate::node::{ComponentKind, DEP_CONTAINER, NO_NODE, NodeFlags};
use crate::resolve::{self, ResolveCtx};
use crate::tree::{ROOT_IDX, Tree};

/// Computes `(cqw_basis, cqh_basis)` for `idx` by walking up ancestors in `tree`
/// (CSS Contain 3 §6: width from nearest `inline-size`/`size` container, height from nearest
/// `size` container).
pub(crate) fn container_units_for(tree: &Tree, idx: u32) -> (Option<f32>, Option<f32>) {
    let (mut w, mut h) = (None, None);
    let (mut found_w, mut found_h) = (false, false);
    let mut p = tree.node(idx).parent;
    let mut steps = 0usize;
    let limit = tree.nodes.len();
    while p != NO_NODE && p != ROOT_IDX && !(found_w && found_h) && steps <= limit {
        let a = tree.node(p);
        if let Some(full) = a.full.as_deref() {
            let ct = full.container_type;
            if !found_w && matches!(ct, ContainerType::Size | ContainerType::InlineSize) {
                w = full.container_box.map(|b| b.0);
                found_w = true;
            }
            if !found_h && ct == ContainerType::Size {
                h = full.container_box.map(|b| b.1);
                found_h = true;
            }
        }
        p = a.parent;
        steps += 1;
    }
    (w, h)
}

/// Finds the nearest query container ancestor of `idx` matching `q` (CSS Contain 3 §2.1).
fn find_container(tree: &Tree, idx: u32, q: &css_schema::ContainerQuery) -> Option<u32> {
    let (reads_w, reads_h) = css_match::query_reads_size(&q.condition);
    let mut p = tree.node(idx).parent;
    let mut steps = 0usize;
    let limit = tree.nodes.len();
    while p != NO_NODE && p != ROOT_IDX && steps <= limit {
        let a = tree.node(p);
        let ct = a
            .full
            .as_deref()
            .map_or(ContainerType::Normal, |f| f.container_type);
        let fits = match ct {
            _ if !reads_w && !reads_h => true,
            ContainerType::Size => true,
            ContainerType::InlineSize => !reads_h,
            _ => false,
        };
        let named = q.name.as_ref().is_none_or(|name| {
            a.full
                .as_deref()
                .is_some_and(|f| f.container_names.iter().any(|x| x == name))
        });
        if fits && named {
            return Some(p);
        }
        p = a.parent;
        steps += 1;
    }
    None
}

/// Evaluates whether `@container` condition `c` holds for node `idx`.
pub(crate) fn container_condition_holds(
    tree: &Tree,
    sheet: &Sheet,
    c: u16,
    idx: u32,
    env: &MatchEnv,
    has_sized_containers: bool,
) -> bool {
    let Some(cond) = sheet.stylesheet().containers.get(usize::from(c)) else {
        return false;
    };
    cond.queries.iter().all(|q| {
        let Some(p) = find_container(tree, idx, q) else {
            return false;
        };
        let a = tree.node(p);
        let size = a.full.as_deref().and_then(|f| f.container_box);
        let plain = css_match::ContainerFacts {
            size,
            env,
            font_size: a.em,
            container_units: if has_sized_containers {
                container_units_for(tree, p)
            } else {
                (None, None)
            },
            style: None,
        };
        if !css_match::query_reads_style(&q.condition) {
            return css_match::container_query_holds(&q.condition, &plain);
        }
        let registered = &sheet.stylesheet().properties;
        let len = |l: css_schema::Length| plain.len(l);
        let dark = a
            .inherited
            .as_deref()
            .map_or(env.dark, |inh| css_paint::used_dark(&[], inh, env.dark));
        let empty = Vars::new();
        let vars = a.vars.as_ref().unwrap_or(&empty);
        let style = |name: &str, value: Option<&[css_schema::Component]>| {
            css_vars::style_query_holds(vars, name, value, registered, dark, &len)
        };
        css_match::container_query_holds(
            &q.condition,
            &css_match::ContainerFacts {
                style: Some(&style),
                ..plain
            },
        )
    })
}

impl NucRnEngine {
    /// Populates `self.scratch_rules` for `idx`, evaluating any `@container` conditions on
    /// matched rules. Returns `true` if any matched rule carried a `@container` condition.
    pub(crate) fn collect_applying_rules_full(&mut self, idx: u32) -> bool {
        self.scratch_rules.clear();
        let Some(sheet) = self.sheet.as_ref() else {
            return false;
        };
        let Some(matched) = self.tree.node(idx).matched.as_ref() else {
            return false;
        };
        let media_len = sheet.stylesheet().media.len();
        if sheet.stylesheet().containers.is_empty()
            || !matched.conds.iter().any(|&c| usize::from(c) >= media_len)
        {
            sheet.applying_into(
                matched,
                &self.media_bits,
                self.tree.states(idx),
                false,
                &mut self.scratch_rules,
            );
            return false;
        }

        let match_env = self.to_match_env();
        let has_sized = !self.full.containers.is_empty();
        let mut held: Vec<u16> = Vec::new();
        for &c in &matched.conds {
            if let Some(ci) = usize::from(c)
                .checked_sub(media_len)
                .and_then(|v| u16::try_from(v).ok())
                && container_condition_holds(&self.tree, sheet, ci, idx, &match_env, has_sized)
            {
                held.push(ci);
            }
        }
        let bits = sheet.node_bits(&self.media_bits, &held);
        sheet.applying_into(
            matched,
            &bits,
            self.tree.states(idx),
            false,
            &mut self.scratch_rules,
        );
        true
    }

    /// Marks descendants of container `container_idx` that read containers dirty for resolve.
    pub(crate) fn mark_container_descendants_dirty(&mut self, container_idx: u32) {
        let mut stack: Vec<u32> = self.tree.node(container_idx).children.clone();
        while let Some(c) = stack.pop() {
            let n = self.tree.node(c);
            if !n.flags.has(NodeFlags::ALIVE) {
                continue;
            }
            let reads = (n.env_deps & DEP_CONTAINER) != 0
                || n.full.as_deref().is_some_and(|f| f.reads_containers);
            if reads {
                self.mark_dirty_resolve(c);
            }
            let kids = &self.tree.node(c).children;
            if !kids.is_empty() {
                stack.extend_from_slice(kids);
            }
        }
    }

    /// After a Taffy pass on `root_idx`: checks every query container inside the island.
    /// If any container's content box moved, updates its `container_box` and immediately
    /// restyles dependent `CssView` layout styles inside the island (deferring paint & motion
    /// finalization until after convergence), while marking affected foreign nodes and
    /// cross-island descendants `DIRTY_RESOLVE` so a follow-up `commit()` emits real style
    /// patches without overwriting `node.resolved`.
    ///
    /// Returns `(island_restyled, restyled_foreign_count, needs_commit)`.
    pub(crate) fn check_containers_in_island(&mut self, root_idx: u32) -> (bool, u32, bool) {
        if self.full.containers.is_empty() {
            return (false, 0, false);
        }

        // Collect containers inside this island whose content box moved.
        let mut moved: Vec<u32> = Vec::new();
        let mut stack = vec![root_idx];
        while let Some(idx) = stack.pop() {
            let node = self.tree.node(idx);
            if !node.flags.has(NodeFlags::ALIVE) || node.kind != ComponentKind::CssView {
                continue;
            }
            if let Some(full) = node.full.as_deref()
                && full.container_type != ContainerType::Normal
            {
                let content = css_layout::container_content_box(&full.layout);
                let unchanged = full
                    .container_box
                    .is_some_and(|prev| css_layout::container_box_eq(prev, content));
                if !unchanged {
                    moved.push(idx);
                }
            }
            stack.extend_from_slice(&node.children);
        }

        if moved.is_empty() {
            return (false, 0, false);
        }

        for &c_idx in &moved {
            let content = {
                let full = self
                    .tree
                    .node(c_idx)
                    .full
                    .as_deref()
                    .expect("container has FullNodeData");
                css_layout::container_content_box(&full.layout)
            };
            if let Some(full) = self.tree.node_mut(c_idx).full.as_deref_mut() {
                full.container_box = Some(content);
            }
        }

        let rf = self.root_font_size();
        let vals_env = crate::engine::to_values_env(&self.env);
        let base_lens = Lens::new(rf, &vals_env);
        let root_base_inherited = Inherited::root(rf);

        let mut out = ContainerRestyleOut::default();

        for c_idx in moved {
            let kids = self.tree.node(c_idx).children.clone();
            for kid in kids {
                self.restyle_container_descendant(
                    kid,
                    false,
                    true,
                    &base_lens,
                    &root_base_inherited,
                    &mut out,
                );
            }
        }

        (out.any_in_island, out.restyled_foreign, out.needs_commit)
    }

    fn restyle_container_descendant(
        &mut self,
        idx: u32,
        force: bool,
        in_island: bool,
        base_lens: &Lens,
        root_base_inherited: &Inherited,
        out: &mut ContainerRestyleOut,
    ) {
        let (alive, kind, reads) = {
            let n = self.tree.node(idx);
            let reads = (n.env_deps & DEP_CONTAINER) != 0
                || n.full.as_deref().is_some_and(|f| f.reads_containers);
            (n.flags.has(NodeFlags::ALIVE), n.kind, reads)
        };
        if !alive {
            return;
        }

        let is_css = kind == ComponentKind::CssView;
        if !in_island {
            // Descendant beyond a foreign boundary (separate nested island or foreign subtree):
            // mark dirty and request a follow-up `commit()` so its next commit / layout pass
            // picks up the updated container box.
            if reads || force {
                self.mark_dirty_resolve(idx);
                if is_css {
                    invalidate_layout_up(&mut self.tree, idx);
                }
                out.needs_commit = true;
            }
            let kids = self.tree.node(idx).children.clone();
            for c in kids {
                self.restyle_container_descendant(
                    c,
                    force,
                    false,
                    base_lens,
                    root_base_inherited,
                    out,
                );
            }
            return;
        }

        let mut next_force = force;
        if reads || force {
            let reads_conds = self.collect_applying_rules_full(idx);
            let parent_idx = self.tree.node(idx).parent;
            let (parent_vars, parent_inherited_arc, parent_em) = if parent_idx != NO_NODE {
                let p = self.tree.node(parent_idx);
                (p.vars.clone(), p.inherited.clone(), p.em)
            } else {
                (None, None, base_lens.rf)
            };
            let parent_inherited_ref = parent_inherited_arc
                .as_deref()
                .unwrap_or(root_base_inherited);
            let parent_container = if parent_idx != NO_NODE {
                self.tree
                    .node(parent_idx)
                    .full
                    .as_deref()
                    .map_or((ContainerType::Normal, &[][..]), |f| {
                        (f.container_type, f.container_names.as_slice())
                    })
            } else {
                (ContainerType::Normal, &[][..])
            };
            let cq = container_units_for(&self.tree, idx);
            let want_full = wants_full_resolution(&self.tree, idx);
            let sheet_has_motion = self.motion.sheet_has_motion;

            let res = {
                let node = self.tree.node(idx);
                let ctx = ResolveCtx {
                    sheet: self.sheet.as_ref(),
                    applying_rules: &self.scratch_rules,
                    surface_id: node.surface_id,
                    tag: node.tag,
                    kind: node.kind,
                    dir_attr: node.dir_attr,
                    inline_vars: self.tree.node_inline_vars(idx),
                    watched_states: u32::from(node.watched_states),
                    parent_vars: parent_vars.as_ref(),
                    parent_inherited: parent_inherited_ref,
                    parent_em,
                    base_lens,
                    font_scale: self.env.font_scale,
                    prefers_dark: self.env.dark != 0,
                    high_contrast: self.env.high_contrast != 0,
                    color_roles: &self.color_roles,
                    is_root: false,
                    sheet_has_motion,
                    include_starting: false,
                    track_motion_channels: false,
                    container_units: cq,
                    parent_container,
                    want_full,
                };
                resolve::resolve_node(&ctx)
            };

            let next_vars = if res.vars.is_empty() {
                None
            } else {
                Some(res.vars)
            };
            let next_inherited = if let Some(p_arc) = parent_inherited_arc.as_ref()
                && **p_arc == res.inherited
            {
                Arc::clone(p_arc)
            } else {
                Arc::new(res.inherited)
            };
            let mut next_env_deps = res.env_deps;
            if reads_conds {
                next_env_deps |= DEP_CONTAINER;
            }

            let (vars_changed, inh_changed, em_changed) = {
                let node = self.tree.node(idx);
                let vc = match (&node.vars, &next_vars) {
                    (Some(a), Some(b)) => !a.ptr_eq(b) && a != b,
                    (None, None) => false,
                    _ => true,
                };
                let ic = match &node.inherited {
                    Some(a) => !Arc::ptr_eq(a, &next_inherited) && **a != *next_inherited,
                    None => true,
                };
                let ec = node.em.to_bits() != res.em.to_bits();
                (vc, ic, ec)
            };

            if is_css {
                {
                    let node = self.tree.node_mut(idx);
                    node.vars = next_vars;
                    node.inherited = Some(next_inherited);
                    node.em = res.em;
                    node.env_deps = next_env_deps;
                }
                if let Some(fr) = res.full {
                    // Defer paint and transition evaluation to `finalize_island_paint_and_motion`
                    // so intermediate `@container` passes never fire spurious transitions.
                    self.apply_full_layout_only(idx, fr, reads_conds, true);
                }
            } else {
                // Direct foreign leaf inside the island: NEVER overwrite `node.resolved` (or its
                // `vars`/`inherited`/`em`) here, otherwise the follow-up `commit()` would diff the
                // new style against an already-overwritten `resolved` and emit an empty patch.
                let mut probe = res.resolved;
                let changed_patch = probe.diff_against(self.tree.node(idx).resolved.as_deref());
                if reads_conds {
                    self.tree.node_mut(idx).env_deps |= DEP_CONTAINER;
                }
                if let Some(fr) = res.full {
                    self.apply_full_layout_only(idx, fr, reads_conds, false);
                }
                self.mark_dirty_resolve(idx);
                if changed_patch {
                    out.restyled_foreign += 1;
                }
                out.needs_commit = true;
            }

            invalidate_layout_up(&mut self.tree, idx);
            out.any_in_island = true;
            if vars_changed || inh_changed || em_changed {
                next_force = true;
            }
        }

        let kids = self.tree.node(idx).children.clone();
        let next_in_island = is_css;
        for c in kids {
            self.restyle_container_descendant(
                c,
                next_force,
                next_in_island,
                base_lens,
                root_base_inherited,
                out,
            );
        }
    }
}

#[derive(Default)]
struct ContainerRestyleOut {
    any_in_island: bool,
    restyled_foreign: u32,
    needs_commit: bool,
}
