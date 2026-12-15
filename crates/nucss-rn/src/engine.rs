//! Stateful style engine (`NucRnEngine`): incremental selector matching, invalidation,
//! multi-surface commit, `FOCUS_WITHIN` propagation, `get_resolved`, and `get_var`.

#[cfg(feature = "full")]
use std::rc::Rc;
use std::sync::Arc;

use css_match::{
    Entry, Env as MatchEnv, FxHashMap, Insets as MatchInsets, MatchCache, MatchTree, Matcher,
    NodeMatch, Reach, Sheet,
};
use css_paint::Inherited;
use css_schema::{ComponentId, Contrast, Platform, Pseudo, Selector, State};
use css_values::{Env as ValuesEnv, Insets as ValuesInsets, Lens, ROOT_FONT_SIZE, changed_vars, env_vars};
use css_vars::Vars;

use crate::motion::{KeyframesCtx, MotionEngine};
use crate::node::{DEP_ENV_MASK, DEP_SCHEME, DEP_VIEWPORT, NO_NODE, NodeFlags};
use crate::patch::{
    NUC_RN_ALL_SURFACES, NUC_RN_PATCH_FLAG_HAS_IMPORTANT, NUC_RN_PATCH_FLAG_HAS_MOTION,
    NUC_RN_PATCH_FLAG_NEEDS_NON_COLLAPSABLE, NUC_RN_RESET_MOTION_EMIT_CANCEL,
    NUC_RN_RESET_MOTION_SUBTREE, NUC_RN_STATE_ACTIVE, NUC_RN_STATE_DISABLED, NUC_RN_STATE_FOCUS,
    NUC_RN_STATE_HOVER, NucRnEnvironment, NucRnImportantMasks, NucRnMetrics, NucRnMotionEvent,
    NucRnMotionSchedule, NucRnStylePatch, NucRnVarValue, ResolvedStyle,
};
use crate::resolve::{self, ColorRoles, ResolveCtx, ResolvedMotionData};
use crate::tree::{ROOT_IDX, Tree};

/// Per-commit memoization entry for style sharing across nodes with identical
/// `(matched_ptr, ComponentKind, relevant_states, parent_vars, parent_inherited, parent_em)`.
struct CachedNodeRes {
    matched: Option<Arc<NodeMatch>>,
    parent_inherited: Option<Arc<Inherited>>,
    parent_vars: Option<Vars>,
    vars: Option<Vars>,
    inherited: Arc<Inherited>,
    em: f32,
    env_deps: u16,
    resolved: ResolvedStyle,
    motion: Option<ResolvedMotionData>,
    #[cfg(feature = "full")]
    full: Option<Arc<crate::resolve::FullResolution>>,
    #[cfg(feature = "full")]
    full_layout: Option<Rc<crate::full::CachedFullLayout>>,
}

type CommitCacheKey = (usize, u8, u16, usize, u32);
type CommitCache = FxHashMap<CommitCacheKey, Vec<CachedNodeRes>>;
type DisabledAttrCompound = (Option<ComponentId>, Vec<String>);

const USER_STATE_MASK: u16 = State::PRESSED
    | State::FOCUSED
    | State::CHECKED
    | State::DISABLED
    | State::HOVER
    | State::INVALID;

const ABI_STATE_MASK: u16 = USER_STATE_MASK | State::FOCUS_WITHIN;

/// Standalone, self-contained style engine for `@nucss/rn-lite`.
/// Contains zero thread-local state.
pub struct NucRnEngine {
    pub(crate) tree: Tree,
    pub(crate) sheet: Option<Sheet>,
    pub(crate) match_cache: MatchCache,
    pub(crate) match_cache_needs_reset: bool,
    pub(crate) media_bits: Vec<bool>,
    pub(crate) sheet_watched_states: u32,
    pub(crate) sheet_reads_disabled_attr: bool,
    pub(crate) disabled_attr_compounds: Vec<DisabledAttrCompound>,
    pub(crate) env: NucRnEnvironment,
    platform: Platform,
    pub(crate) color_roles: ColorRoles,
    pub(crate) last_error: String,
    pub(crate) total_commits: u64,
    pub(crate) last_commit_visited: u64,
    pub(crate) last_commit_emitted: u64,
    pub(crate) last_commit_layout_changed: u64,
    pub(crate) scratch_rules: Vec<u32>,
    pub(crate) motion: MotionEngine,
    #[cfg(feature = "full")]
    pub(crate) full: crate::full::FullEngineState,
}

impl Default for NucRnEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl NucRnEngine {
    pub fn new() -> Self {
        Self {
            tree: Tree::new(),
            sheet: None,
            match_cache: MatchCache::new(),
            match_cache_needs_reset: false,
            media_bits: Vec::new(),
            sheet_watched_states: 0,
            sheet_reads_disabled_attr: false,
            disabled_attr_compounds: Vec::new(),
            env: NucRnEnvironment::default(),
            // The native target is fixed for the engine's lifetime, independent of window updates.
            platform: match std::env::consts::OS {
                "android" => Platform::Android,
                "ios" | "tvos" | "visionos" => Platform::Ios,
                "macos" => Platform::Macos,
                "windows" => Platform::Windows,
                "linux" => Platform::Linux,
                _ => Platform::Web,
            },
            color_roles: ColorRoles::default(),
            last_error: String::new(),
            total_commits: 0,
            last_commit_visited: 0,
            last_commit_emitted: 0,
            last_commit_layout_changed: 0,
            scratch_rules: Vec::new(),
            motion: MotionEngine::new(),
            #[cfg(feature = "full")]
            full: crate::full::FullEngineState::new(),
        }
    }

    pub fn last_error(&self) -> &str {
        &self.last_error
    }

    /// Loads or hot-reloads a compiled binary `StyleSheet` (postcard bytes).
    pub fn set_stylesheet(&mut self, bytes: &[u8]) -> Result<(), String> {
        match Sheet::from_bytes(bytes) {
            Ok((sheet, _diags)) => {
                let match_env = self.to_match_env();
                self.media_bits = sheet.condition_bits(&match_env);
                let (watched_states, reads_disabled_attr, disabled_attr_compounds) =
                    compute_sheet_state_info(&sheet);
                self.sheet_watched_states = watched_states;
                self.sheet_reads_disabled_attr = reads_disabled_attr;
                self.disabled_attr_compounds = disabled_attr_compounds;
                self.motion.on_stylesheet_changed(sheet.stylesheet());
                #[cfg(feature = "full")]
                self.full.on_stylesheet_changed(&sheet);
                self.sheet = Some(sheet);
                self.match_cache = MatchCache::new();
                self.match_cache_needs_reset = false;
                self.last_error.clear();
                self.mark_all_dirty_match();
                Ok(())
            }
            Err(diag) => {
                self.last_error = diag.message.clone();
                Err(diag.message)
            }
        }
    }

    /// Updates viewport, safe-area insets, font scale, color scheme, and accessibility preferences.
    pub fn set_environment(&mut self, env: NucRnEnvironment) -> bool {
        if self.env == env {
            return false;
        }
        let old_env = self.env;
        self.env = env;

        #[cfg(feature = "full")]
        if old_env.scale.to_bits() != env.scale.to_bits() {
            self.full.surface_point_scales.clear();
        }

        let old_vals = to_values_env(&old_env);
        let new_vals = to_values_env(&env);
        let old_ev = env_vars(&old_vals);
        let new_ev = env_vars(&new_vals);
        let changed_ev = changed_vars(&old_ev, &new_ev);

        let viewport_changed = old_env.width.to_bits() != env.width.to_bits()
            || old_env.height.to_bits() != env.height.to_bits()
            || old_env.safe_area_top.to_bits() != env.safe_area_top.to_bits()
            || old_env.safe_area_right.to_bits() != env.safe_area_right.to_bits()
            || old_env.safe_area_bottom.to_bits() != env.safe_area_bottom.to_bits()
            || old_env.safe_area_left.to_bits() != env.safe_area_left.to_bits()
            || old_env.keyboard_bottom.to_bits() != env.keyboard_bottom.to_bits();

        let font_scale_changed = old_env.font_scale.to_bits() != env.font_scale.to_bits();
        let dark_changed = old_env.dark != env.dark;
        let contrast_changed = old_env.high_contrast != env.high_contrast;

        let old_bits = std::mem::take(&mut self.media_bits);
        if let Some(sheet) = &self.sheet {
            let match_env = self.to_match_env();
            self.media_bits = sheet.condition_bits(&match_env);
        }

        let changed_media: Vec<u16> = (0..self.media_bits.len().max(old_bits.len()))
            .filter(|&i| old_bits.get(i).copied().unwrap_or(false) != self.media_bits.get(i).copied().unwrap_or(false))
            .map(|i| i as u16)
            .collect();

        if font_scale_changed {
            self.mark_all_dirty_resolve();
            return true;
        }

        // Targeted invalidation: only mark nodes whose media queries, env(), viewport, or color scheme changed.
        let has_registered_props = self
            .sheet
            .as_ref()
            .is_some_and(|s| !s.stylesheet().properties.is_empty());
        let mut to_mark: Vec<u32> = Vec::new();
        for (idx, node) in self.tree.nodes.iter().enumerate() {
            if !node.flags.has(NodeFlags::ALIVE) {
                continue;
            }
            let mut dirty = false;
            if idx == ROOT_IDX as usize
                && has_registered_props
                && (viewport_changed || changed_ev != 0)
            {
                dirty = true;
            }
            if !dirty
                && (dark_changed || contrast_changed)
                && (idx == ROOT_IDX as usize || (node.env_deps & DEP_SCHEME) != 0)
            {
                dirty = true;
            }
            if !dirty && changed_ev != 0 && (node.env_deps & DEP_ENV_MASK & changed_ev) != 0 {
                dirty = true;
            }
            if !dirty && viewport_changed && (node.env_deps & DEP_VIEWPORT) != 0 {
                dirty = true;
            }
            if !dirty
                && !changed_media.is_empty()
                && let Some(m) = node.matched.as_ref()
                && m.conds.iter().any(|c| changed_media.contains(c))
            {
                dirty = true;
            }
            if dirty {
                to_mark.push(idx as u32);
            }
        }
        for idx in to_mark {
            self.mark_dirty_resolve(idx);
        }
        true
    }

    /// Overrides the system `ColorRole 0..=25` palette for light (`dark = false`) or dark (`dark = true`).
    pub fn set_color_roles(&mut self, dark: bool, roles: &[u32]) -> bool {
        let target = if dark {
            &mut self.color_roles.dark
        } else {
            &mut self.color_roles.light
        };
        let n = roles.len().min(target.len());
        if target[..n] == roles[..n] {
            return false;
        }
        target[..n].copy_from_slice(&roles[..n]);

        if dark == (self.env.dark != 0) {
            let mut to_mark = Vec::new();
            for (idx, node) in self.tree.nodes.iter().enumerate() {
                if node.flags.has(NodeFlags::ALIVE)
                    && (idx == ROOT_IDX as usize || (node.env_deps & DEP_SCHEME) != 0)
                {
                    to_mark.push(idx as u32);
                }
            }
            for idx in to_mark {
                self.mark_dirty_resolve(idx);
            }
        }
        true
    }

    pub fn set_root_classes(&mut self, classes: &str) -> bool {
        let (changed, old_classes, freed) = self.tree.set_root_classes(classes);
        if !changed {
            return false;
        }
        if freed {
            self.match_cache_needs_reset = true;
        }
        self.mark_dirty_match(ROOT_IDX);
        let new_classes = self.tree.node_classes(ROOT_IDX).to_vec();
        self.invalidate_for_class_change(ROOT_IDX, &old_classes, &new_classes);
        true
    }

    pub fn set_root_attr(&mut self, key: &str, val: Option<&str>) -> bool {
        let (changed, dir_changed) = self.tree.set_root_attr(key, val);
        if !changed {
            return false;
        }
        self.mark_dirty_match(ROOT_IDX);
        let key_lower = key.to_ascii_lowercase();
        self.invalidate_for_attr_change(ROOT_IDX, &[key_lower]);
        if dir_changed {
            self.mark_subtree_dirty_match(ROOT_IDX);
        }
        true
    }

    pub fn set_root_var(&mut self, name: &str, val: Option<&str>) -> bool {
        if !self.tree.set_root_var(name, val) {
            return false;
        }
        self.mark_dirty_resolve(ROOT_IDX);
        true
    }

    /// Inserts or updates a node. Strictly idempotent: identical inputs return `false` and mark nothing dirty.
    #[allow(clippy::too_many_arguments)]
    pub fn upsert_node(
        &mut self,
        surface_id: i32,
        tag: i32,
        parent_tag: i32,
        component_kind: u32,
        class_name: &str,
        attrs: &[(&str, &str)],
        inline_vars: &[(&str, &str)],
    ) -> bool {
        let outcome = self.tree.upsert_node(
            surface_id,
            tag,
            parent_tag,
            component_kind,
            class_name,
            attrs,
            inline_vars,
        );
        if !outcome.changed {
            return false;
        }
        if outcome.class_slot_freed {
            self.match_cache_needs_reset = true;
        }

        let idx = outcome.idx;
        if !outcome.is_new
            && (outcome.parent_changed || outcome.kind_changed)
            && self.tree.node(idx).flags.has(NodeFlags::HAS_MOTION)
        {
            if self.motion.has_active_txn_for(surface_id) {
                self.motion
                    .record_txn_snapshot(surface_id, tag, idx, self.tree.node(idx));
            }
            self.motion.reset_node(&mut self.tree, idx, false, false);
        }
        if outcome.is_new || outcome.parent_changed || outcome.kind_changed {
            #[cfg(feature = "full")]
            {
                if outcome.parent_changed && outcome.old_parent != NO_NODE {
                    self.full.defer_layout_children(outcome.old_parent);
                    crate::full::invalidate_layout_up(&mut self.tree, outcome.old_parent);
                    if self.tree.node(outcome.old_parent).kind == crate::node::ComponentKind::CssView {
                        self.mark_dirty_resolve(outcome.old_parent);
                    }
                }
                let cur_p = self.tree.node(idx).parent;
                if cur_p != NO_NODE {
                    self.full.defer_layout_children(cur_p);
                    crate::full::invalidate_layout_up(&mut self.tree, cur_p);
                    if self.tree.node(cur_p).kind == crate::node::ComponentKind::CssView {
                        self.mark_dirty_resolve(cur_p);
                    }
                }
                if !crate::full::needs_full_node_data(&self.tree, idx) {
                    self.full.release_node(idx, self.tree.node_mut(idx));
                } else {
                    crate::full::invalidate_layout_up(&mut self.tree, idx);
                }
                if outcome.kind_changed {
                    let kids = self.tree.node(idx).children.clone();
                    for c in kids {
                        if !crate::full::needs_full_node_data(&self.tree, c) {
                            self.full.release_node(c, self.tree.node_mut(c));
                        } else {
                            self.mark_dirty_resolve(c);
                        }
                    }
                }
            }
            self.mark_dirty_match(idx);
            if outcome.parent_changed && !outcome.is_new {
                // Subtree may depend on ancestor combinators or inherited styles.
                self.mark_subtree_dirty_match(idx);
            }
            self.invalidate_structural_neighbors(idx, outcome.old_parent);
            if outcome.parent_changed {
                self.recompute_focus_within_up(outcome.old_parent);
                self.recompute_focus_within_up(self.tree.node(idx).parent);
            }
        }
        if outcome.classes_changed {
            self.mark_dirty_match(idx);
            if !outcome.is_new {
                let new_classes = self.tree.node_classes(idx).to_vec();
                self.invalidate_for_class_change(idx, &outcome.old_classes, &new_classes);
            }
        }
        if outcome.attrs_changed {
            self.mark_dirty_match(idx);
            if !outcome.is_new {
                self.invalidate_for_attr_change(idx, &outcome.changed_attr_keys);
            }
        }
        if outcome.dir_changed {
            self.mark_subtree_dirty_match(idx);
        }
        if outcome.inline_vars_changed {
            self.mark_dirty_resolve(idx);
        }

        #[cfg(feature = "full")]
        if outcome.is_new || outcome.kind_changed || outcome.parent_changed {
            self.full.bump_layout_prep_gen();
        }
        // Update cached `watched_states` eagerly so `node_watched_states` is accurate even before commit.
        if (outcome.is_new || outcome.kind_changed || outcome.classes_changed)
            && self.sheet.is_some()
        {
            let watched = self.compute_node_watched_states(idx, 0);
            self.tree.node_mut(idx).watched_states = watched;
        }

        true
    }

    pub fn set_children(&mut self, surface_id: i32, parent_tag: i32, child_tags: &[i32]) {
        let Some(outcome) = self.tree.set_children(surface_id, parent_tag, child_tags) else {
            return;
        };
        let parent_idx = outcome.parent_idx;
        let kids = self.tree.node(parent_idx).children.clone();
        #[cfg(feature = "full")]
        {
            self.full.bump_layout_prep_gen();
            self.full.defer_layout_children(parent_idx);
            crate::full::invalidate_layout_up(&mut self.tree, parent_idx);
            if self.tree.node(parent_idx).kind == crate::node::ComponentKind::CssView {
                self.mark_dirty_resolve(parent_idx);
            }
            for &old_p in &outcome.old_parents {
                if self.tree.node(old_p).flags.has(NodeFlags::ALIVE) {
                    self.full.defer_layout_children(old_p);
                    crate::full::invalidate_layout_up(&mut self.tree, old_p);
                    if self.tree.node(old_p).kind == crate::node::ComponentKind::CssView {
                        self.mark_dirty_resolve(old_p);
                    }
                }
            }
            for &moved in &outcome.moved_children {
                if !crate::full::needs_full_node_data(&self.tree, moved) {
                    self.full.release_node(moved, self.tree.node_mut(moved));
                }
            }
        }
        for &c in &kids {
            self.mark_dirty_match(c);
        }
        for &moved in &outcome.moved_children {
            if self.tree.node(moved).flags.has(NodeFlags::HAS_MOTION) {
                if self.motion.has_active_txn_for(surface_id) {
                    let mtag = self.tree.node(moved).tag;
                    self.motion
                        .record_txn_snapshot(surface_id, mtag, moved, self.tree.node(moved));
                }
                self.motion.reset_node(&mut self.tree, moved, false, false);
            }
            self.mark_subtree_dirty_match(moved);
        }
        let (structural_above, reads_children) = self
            .sheet
            .as_ref()
            .map_or((false, false), |s| {
                (s.complex().structural_above, s.complex().reads_children)
            });
        if structural_above {
            for &c in &kids {
                self.mark_subtree_dirty_match(c);
            }
        }
        if reads_children {
            self.mark_dirty_match(parent_idx);
            self.mark_ancestors_dirty_match(parent_idx);
        }
        self.recompute_focus_within_up(parent_idx);
        for &old_p in &outcome.old_parents {
            if self.tree.node(old_p).flags.has(NodeFlags::ALIVE) {
                self.invalidate_parent_children_changed(old_p);
                self.recompute_focus_within_up(old_p);
            }
        }
    }

    pub fn remove_node(&mut self, surface_id: i32, tag: i32) {
        let removed_idx = self.tree.get_idx(surface_id, tag);
        if let Some(idx) = removed_idx {
            #[cfg(feature = "full")]
            self.full.release_node(idx, self.tree.node_mut(idx));
            if self.tree.node(idx).flags.has(NodeFlags::HAS_MOTION)
                && self.motion.has_active_txn_for(surface_id)
            {
                self.motion
                    .record_txn_snapshot(surface_id, tag, idx, self.tree.node(idx));
            }
        }
        let (removed, old_parent, freed) = self.tree.remove_node(surface_id, tag);
        if !removed {
            return;
        }
        if let Some(idx) = removed_idx {
            self.motion.on_remove_node(idx);
        }
        #[cfg(feature = "full")]
        {
            self.full.bump_layout_prep_gen();
            if old_parent != NO_NODE && self.tree.node(old_parent).flags.has(NodeFlags::ALIVE) {
                self.full.defer_layout_children(old_parent);
                crate::full::invalidate_layout_up(&mut self.tree, old_parent);
                if self.tree.node(old_parent).kind == crate::node::ComponentKind::CssView {
                    self.mark_dirty_resolve(old_parent);
                }
            }
        }
        if freed {
            self.match_cache_needs_reset = true;
        }
        if old_parent != NO_NODE && self.tree.node(old_parent).flags.has(NodeFlags::ALIVE) {
            self.invalidate_parent_children_changed(old_parent);
            self.recompute_focus_within_up(old_parent);
        }
    }

    pub fn remove_surface(&mut self, surface_id: i32) {
        let surface_indices = self
            .tree
            .surfaces
            .get(&surface_id)
            .cloned()
            .unwrap_or_default();
        #[cfg(feature = "full")]
        {
            self.full.surface_point_scales.remove(&surface_id);
            for &idx in &surface_indices {
                self.full.release_node(idx, self.tree.node_mut(idx));
            }
        }
        let (removed, freed) = self.tree.remove_surface(surface_id);
        self.motion.on_remove_surface(surface_id, &surface_indices);
        if removed == 0 {
            return;
        }
        if freed || removed > 0 {
            // Drop cached NodeMatches from the unmounted surface so zero memory leaks remain.
            self.match_cache = MatchCache::new();
            self.match_cache_needs_reset = false;
        }
        if self.sheet.as_ref().is_some_and(|s| s.complex().reads_children) {
            self.mark_dirty_match(ROOT_IDX);
        }
    }

    /// Updates interactive state bits (`ACTIVE`, `FOCUS`, `CHECKED`, `DISABLED`, `HOVER`, `INVALID`)
    /// and maintains `FOCUS_WITHIN` automatically up the surface ancestor chain.
    /// Returns `true` if any watched selector/style was invalidated.
    pub fn set_state(&mut self, surface_id: i32, tag: i32, state_bits: u32) -> bool {
        let Some(idx) = self.tree.get_idx(surface_id, tag) else {
            return false;
        };
        let new_user = (state_bits as u16) & USER_STATE_MASK;
        let old_states = self.tree.node(idx).states;
        let old_user = old_states & USER_STATE_MASK;
        if new_user == old_user {
            return false;
        }

        let diff_user = new_user ^ old_user;
        // Preserve FOCUS_WITHIN for now; recomputed below if FOCUSED flipped.
        let preserved_fw = old_states & State::FOCUS_WITHIN;
        self.tree.node_mut(idx).states = new_user | preserved_fw;

        let mut state_changes: Vec<(u32, u16)> = vec![(idx, diff_user)];

        if (diff_user & State::FOCUSED) != 0 {
            self.collect_focus_within_changes(idx, &mut state_changes);
        }

        self.invalidate_state_changes(&state_changes)
    }

    fn invalidate_state_changes(&mut self, state_changes: &[(u32, u16)]) -> bool {
        if self.sheet.is_none() || state_changes.is_empty() {
            return false;
        }

        let mut any_invalidated = false;
        for &(n_idx, raw_diff) in state_changes {
            let mut diff = raw_diff;
            if (diff & State::DISABLED) != 0 {
                diff |= State::ENABLED;
            }
            let watched = self.tree.node(n_idx).watched_states;
            let matched_states = self
                .tree
                .node(n_idx)
                .matched
                .as_ref()
                .map_or(0, |m| m.states);
            let (
                complex_states,
                disabled_attr_used,
                state_entries,
                disabled_entries,
                reads_children,
                has_readers,
            ) = {
                let sheet = self.sheet.as_ref().expect("sheet checked above");
                let cs = sheet.complex().states;
                let dis_used = (diff & State::DISABLED) != 0 && self.sheet_reads_disabled_attr;
                if (diff & watched) == 0 && (diff & matched_states) == 0 && !dis_used {
                    continue;
                }
                let se: Vec<Entry> = if (diff & cs.other) != 0 {
                    sheet.invalidation().states(diff).cloned().collect()
                } else {
                    Vec::new()
                };
                let de: Vec<Entry> = if dis_used {
                    sheet.invalidation().attribute("disabled").to_vec()
                } else {
                    Vec::new()
                };
                (
                    cs,
                    dis_used,
                    se,
                    de,
                    sheet.complex().reads_children,
                    !sheet.complex().readers.is_empty(),
                )
            };

            any_invalidated = true;

            if (diff & complex_states.own) != 0 || disabled_attr_used {
                self.mark_dirty_match(n_idx);
            } else if (diff & matched_states) != 0 {
                self.mark_dirty_resolve(n_idx);
            }

            if !state_entries.is_empty() {
                self.apply_invalidation_entries(n_idx, &state_entries);
            }

            if !disabled_entries.is_empty() {
                self.apply_invalidation_entries(n_idx, &disabled_entries);
            }

            if (diff & complex_states.has) != 0 || (disabled_attr_used && reads_children) {
                self.mark_ancestors_dirty_match(n_idx);
                if has_readers {
                    self.mark_surface_subtree_dirty_match(n_idx);
                }
            }
        }

        any_invalidated
    }

    pub fn node_watched_states(&self, surface_id: i32, tag: i32) -> u32 {
        let Some(idx) = self.tree.get_idx(surface_id, tag) else {
            return 0;
        };
        u32::from(self.tree.node(idx).watched_states)
    }

    pub fn sheet_watched_states(&self) -> u32 {
        self.sheet_watched_states
    }

    /// Incrementally commits pending style updates for `surface_id` (or `NUC_RN_ALL_SURFACES` = `-1`)
    /// and invokes `cb` for every node whose resolved style changed or reset.
    pub fn commit<F: FnMut(&NucRnStylePatch)>(&mut self, surface_id: i32, cb: F) -> u32 {
        let emitted = self.commit_styles(surface_id, cb);
        // Child lists deferred by this commit's mutations and resolves are rebuilt once here, so
        // they are not held until a Taffy layout that an app without islands never runs.
        #[cfg(feature = "full")]
        self.full.flush_layout_children(&mut self.tree);
        emitted
    }

    fn commit_styles<F: FnMut(&NucRnStylePatch)>(&mut self, surface_id: i32, mut cb: F) -> u32 {
        self.total_commits += 1;
        self.last_commit_visited = 0;
        self.last_commit_emitted = 0;
        self.last_commit_layout_changed = 0;

        if self.match_cache_needs_reset {
            self.match_cache = MatchCache::new();
            self.match_cache_needs_reset = false;
        }

        let rf = self.root_font_size();
        let vals_env = to_values_env(&self.env);
        let base_lens = Lens::new(rf, &vals_env);
        let root_base_inherited = Inherited::root(rf);

        // 1. Resolve virtual `:root` first if dirty.
        let root_flags = self.tree.node(ROOT_IDX).flags;
        if root_flags.has(NodeFlags::DIRTY_MATCH) || root_flags.has(NodeFlags::DIRTY_RESOLVE) {
            let root_changed = self.resolve_single_root(&base_lens, &root_base_inherited);
            if root_changed {
                // Propagate `:root` changes to EVERY surface root so other surfaces pick it up
                // cleanly even if this commit only targets one `surface_id`.
                let roots: Vec<u32> = self.tree.node(ROOT_IDX).children.clone();
                for r in roots {
                    self.tree.node_mut(r).flags.set(NodeFlags::DIRTY_RESOLVE);
                }
                self.tree
                    .node_mut(ROOT_IDX)
                    .flags
                    .set(NodeFlags::DIRTY_SUBTREE);
            }
        }

        // Fast skip if nothing in the tree is dirty.
        if !self.tree.node(ROOT_IDX).flags.has(NodeFlags::DIRTY_SUBTREE) {
            return 0;
        }

        let surface_roots: Vec<u32> = self
            .tree
            .node(ROOT_IDX)
            .children
            .iter()
            .copied()
            .filter(|&r| {
                let n = self.tree.node(r);
                n.flags.has(NodeFlags::ALIVE)
                    && (surface_id == NUC_RN_ALL_SURFACES || n.surface_id == surface_id)
            })
            .collect();

        let mut visited = 0u64;
        let mut emitted = 0u64;
        let mut layout_changed = 0u64;
        let mut commit_cache = CommitCache::default();

        for r in surface_roots {
            self.walk_commit(
                r,
                false,
                false,
                false,
                &base_lens,
                &root_base_inherited,
                &mut commit_cache,
                &mut visited,
                &mut emitted,
                &mut layout_changed,
                &mut cb,
            );
        }

        // Clear `DIRTY_SUBTREE` on `:root` if no remaining surface root has dirty flags.
        let any_surface_dirty = self.tree.node(ROOT_IDX).children.iter().any(|&r| {
            let f = self.tree.node(r).flags;
            f.has(NodeFlags::ALIVE)
                && (f.has(NodeFlags::DIRTY_MATCH)
                    || f.has(NodeFlags::DIRTY_RESOLVE)
                    || f.has(NodeFlags::DIRTY_SUBTREE))
        });
        if !any_surface_dirty {
            self.tree
                .node_mut(ROOT_IDX)
                .flags
                .clear(NodeFlags::DIRTY_SUBTREE);
        }

        self.last_commit_visited = visited;
        self.last_commit_emitted = emitted;
        self.last_commit_layout_changed = layout_changed;
        emitted as u32
    }

    fn resolve_single_root(&mut self, base_lens: &Lens, root_base_inherited: &Inherited) -> bool {
        let dirty_match = self.tree.node(ROOT_IDX).flags.has(NodeFlags::DIRTY_MATCH);
        if dirty_match {
            let matched = if let Some(sheet) = &self.sheet {
                let mut m = Matcher::new(&self.tree);
                sheet
                    .node_match(&mut self.match_cache, &mut m, ROOT_IDX, true)
                    .matched
            } else {
                None
            };
            self.tree.node_mut(ROOT_IDX).matched = matched;
            if self.sheet.is_some() {
                let mstates = self
                    .tree
                    .node(ROOT_IDX)
                    .matched
                    .as_ref()
                    .map_or(0, |m| m.states);
                let watched = self.compute_node_watched_states(ROOT_IDX, mstates);
                self.tree.node_mut(ROOT_IDX).watched_states = watched;
            }
        }

        self.scratch_rules.clear();
        if let (Some(sheet), Some(matched)) = (&self.sheet, self.tree.node(ROOT_IDX).matched.as_ref())
        {
            sheet.applying_into(
                matched,
                &self.media_bits,
                self.tree.states(ROOT_IDX),
                true,
                &mut self.scratch_rules,
            );
        }

        let res = {
            let root = self.tree.node(ROOT_IDX);
            let ctx = ResolveCtx {
                sheet: self.sheet.as_ref(),
                applying_rules: &self.scratch_rules,
                surface_id: -1,
                tag: 0,
                kind: root.kind,
                dir_attr: root.dir_attr,
                inline_vars: self.tree.node_inline_vars(ROOT_IDX),
                watched_states: u32::from(root.watched_states),
                parent_vars: None,
                parent_inherited: root_base_inherited,
                parent_em: base_lens.rf,
                base_lens,
                font_scale: self.env.font_scale,
                prefers_dark: self.env.dark != 0,
                high_contrast: self.env.high_contrast != 0,
                color_roles: &self.color_roles,
                is_root: true,
                sheet_has_motion: false,
                include_starting: false,
                track_motion_channels: false,
                #[cfg(feature = "full")]
                container_units: (None, None),
                #[cfg(feature = "full")]
                parent_container: (css_schema::ContainerType::Normal, &[]),
                #[cfg(feature = "full")]
                want_full: false,
            };
            resolve::resolve_node(&ctx)
        };

        let root = self.tree.node_mut(ROOT_IDX);
        let vars_changed = root.vars.as_ref() != Some(&res.vars);
        let inh_changed = root.inherited.as_deref() != Some(&res.inherited);
        let em_changed = root.em.to_bits() != res.em.to_bits();

        root.vars = if res.vars.is_empty() {
            None
        } else {
            Some(res.vars)
        };
        root.inherited = Some(Arc::new(res.inherited));
        root.em = res.em;
        root.env_deps = res.env_deps;
        root.flags.clear(NodeFlags::DIRTY_MATCH);
        root.flags.clear(NodeFlags::DIRTY_RESOLVE);

        vars_changed || inh_changed || em_changed
    }

    fn is_node_effectively_hidden(&self, idx: u32) -> bool {
        let node = self.tree.node(idx);
        if node.flags.has(NodeFlags::HAS_MOTION)
            && let Some(m) = self.motion.nodes.get(&idx)
        {
            return m.hidden;
        }
        node.resolved.as_deref().is_some_and(|r| {
            (r.patch.present_layout_mask & crate::patch::NUC_RN_LAYOUT_DISPLAY) != 0
                && r.patch.display == crate::patch::NUC_RN_DISPLAY_NONE
        })
    }

    /// Stores `resolved` on `idx`, runs motion reconciliation when `run_motion` is true, and
    /// emits a `NucRnStylePatch` via `cb` when effective style or full-mode flags changed.
    #[allow(clippy::too_many_arguments)]
    fn commit_and_emit_node<F: FnMut(&NucRnStylePatch)>(
        &mut self,
        idx: u32,
        surface_id: i32,
        tag: i32,
        kind: crate::node::ComponentKind,
        watched_states: u32,
        ancestor_hidden: bool,
        run_motion: bool,
        full_mode_changed: bool,
        prev_target: Option<Box<ResolvedStyle>>,
        mut resolved: ResolvedStyle,
        motion_data: Option<ResolvedMotionData>,
        parent_vars: &Option<Vars>,
        parent_inherited_ref: &Inherited,
        parent_em: f32,
        base_lens: &Lens,
        emitted: &mut u64,
        layout_changed: &mut u64,
        cb: &mut F,
    ) {
        if !run_motion {
            // Zero-overhead fast path when stylesheet declares no motion.
            let node = self.tree.node_mut(idx);
            let should_emit =
                resolved.diff_against(node.resolved.as_deref()) || full_mode_changed;
            let is_empty = resolved.is_empty();
            let empty_reset_patch = if should_emit && is_empty {
                Some(resolved.as_c_patch())
            } else {
                None
            };

            node.resolved = if is_empty {
                None
            } else {
                Some(Box::new(resolved))
            };

            if should_emit {
                *emitted += 1;
                let c_patch = if let Some(stored) = self.tree.node(idx).resolved.as_deref() {
                    stored.as_c_patch()
                } else {
                    empty_reset_patch.unwrap_or_default()
                };
                if (c_patch.changed_layout_mask | c_patch.reset_layout_mask) != 0 {
                    *layout_changed += 1;
                }
                cb(&c_patch);
            }
            return;
        }

        // Motion-aware path: separate pure CSS `node.resolved` (target) from `effective`.
        let empty_vars = Vars::new();
        let node_vars_ref = self.tree.node(idx).vars.as_ref().unwrap_or(&empty_vars);
        let kf_ctx = KeyframesCtx {
            sheet: self.sheet.as_ref(),
            media_bits: &self.media_bits,
            vars: node_vars_ref,
            parent_inherited: parent_inherited_ref,
            parent_em,
            base_lens,
            kind,
            font_scale: self.env.font_scale,
            high_contrast: self.env.high_contrast != 0,
            color_roles: &self.color_roles,
        };

        let mut nflags = self.tree.node(idx).flags;
        let prev_effective = self.motion.on_node_commit(
            idx,
            &mut nflags,
            ancestor_hidden,
            prev_target.as_deref(),
            &resolved,
            motion_data.as_ref(),
            || {
                let mut rules = Vec::new();
                if let (Some(sheet), Some(matched)) =
                    (&self.sheet, self.tree.node(idx).matched.as_ref())
                {
                    sheet.applying_into(
                        matched,
                        &self.media_bits,
                        self.tree.states(idx),
                        false,
                        &mut rules,
                    );
                }
                let n = self.tree.node(idx);
                let sctx = ResolveCtx {
                    sheet: self.sheet.as_ref(),
                    applying_rules: &rules,
                    surface_id: n.surface_id,
                    tag: n.tag,
                    kind: n.kind,
                    dir_attr: n.dir_attr,
                    inline_vars: self.tree.node_inline_vars(idx),
                    watched_states: u32::from(n.watched_states),
                    parent_vars: parent_vars.as_ref(),
                    parent_inherited: parent_inherited_ref,
                    parent_em,
                    base_lens,
                    font_scale: self.env.font_scale,
                    prefers_dark: self.env.dark != 0,
                    high_contrast: self.env.high_contrast != 0,
                    color_roles: &self.color_roles,
                    is_root: false,
                    sheet_has_motion: true,
                    include_starting: true,
                    track_motion_channels: true,
                    #[cfg(feature = "full")]
                    container_units: (None, None),
                    #[cfg(feature = "full")]
                    parent_container: (css_schema::ContainerType::Normal, &[]),
                    #[cfg(feature = "full")]
                    want_full: false,
                };
                let sres = resolve::resolve_node(&sctx);
                let sch = sres
                    .motion
                    .map_or_else(Default::default, |m| m.channels);
                (sres.resolved, sch)
            },
            &kf_ctx,
        );
        self.tree.node_mut(idx).flags = nflags;

        let prev_emitted = prev_effective.as_ref().or(prev_target.as_deref());
        let is_target_empty = resolved.is_empty();

        let mut emitted_style = self
            .motion
            .get_effective(idx)
            .cloned()
            .unwrap_or_else(|| resolved.clone());
        emitted_style.patch.surface_id = surface_id;
        emitted_style.patch.tag = tag;
        emitted_style.patch.watched_states = watched_states;

        let should_emit = emitted_style.diff_against(prev_emitted) || full_mode_changed;

        // Update stored `node.resolved` (pure target) and `motion.effective` before callback.
        self.tree.node_mut(idx).resolved = if is_target_empty {
            None
        } else {
            Some(Box::new(resolved))
        };
        if let Some(mnode) = self.motion.nodes.get_mut(&idx)
            && mnode.effective.is_some()
        {
            mnode.effective = Some(emitted_style.clone());
        }

        if should_emit {
            *emitted += 1;
            let c_patch = emitted_style.as_c_patch();
            if (c_patch.changed_layout_mask | c_patch.reset_layout_mask) != 0 {
                *layout_changed += 1;
            }
            cb(&c_patch);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn walk_commit<F: FnMut(&NucRnStylePatch)>(
        &mut self,
        idx: u32,
        force_resolve: bool,
        parent_yoga_changed: bool,
        ancestor_hidden: bool,
        base_lens: &Lens,
        root_base_inherited: &Inherited,
        commit_cache: &mut CommitCache,
        visited: &mut u64,
        emitted: &mut u64,
        layout_changed: &mut u64,
        cb: &mut F,
    ) {
        let flags = self.tree.node(idx).flags;
        if !flags.has(NodeFlags::ALIVE) {
            return;
        }
        let dirty_match = flags.has(NodeFlags::DIRTY_MATCH);
        let dirty_resolve = flags.has(NodeFlags::DIRTY_RESOLVE);
        let dirty_subtree = flags.has(NodeFlags::DIRTY_SUBTREE);

        let needs_work = dirty_match || dirty_resolve || force_resolve || parent_yoga_changed;
        if !needs_work && !dirty_subtree {
            return;
        }

        let mut children_force_resolve = false;
        #[allow(unused_mut)]
        let mut self_yoga_changed = false;
        #[cfg(feature = "full")]
        struct DeferredBlockCommit {
            fr: Arc<crate::resolve::FullResolution>,
            resolved: ResolvedStyle,
            parent_inherited_arc: Option<Arc<css_paint::Inherited>>,
            parent_vars: Option<Vars>,
            parent_em: f32,
            watched_states: u32,
            prev_native_paint: bool,
            prev_yoga: bool,
            prev_yoga_block: bool,
            full_mode_changed: bool,
        }
        #[cfg(feature = "full")]
        let mut deferred_block: Option<DeferredBlockCommit> = None;
        #[cfg(feature = "full")]
        let (pre_yoga, pre_yoga_block) = self
            .tree
            .node(idx)
            .full
            .as_deref()
            .map_or((false, false), |f| (f.yoga_passthrough, f.yoga_passthrough_block));

        if needs_work {
            *visited += 1;

            if dirty_match {
                let matched = if let Some(sheet) = &self.sheet {
                    let mut m = Matcher::new(&self.tree);
                    sheet
                        .node_match(&mut self.match_cache, &mut m, idx, true)
                        .matched
                } else {
                    None
                };
                self.tree.node_mut(idx).matched = matched;
                let mstates = self
                    .tree
                    .node(idx)
                    .matched
                    .as_ref()
                    .map_or(0, |m| m.states);
                let watched = self.compute_node_watched_states(idx, mstates);
                self.tree.node_mut(idx).watched_states = watched;
            }

            let parent_idx = self.tree.node(idx).parent;
            let (parent_vars, parent_inherited_arc, parent_em) = if parent_idx != NO_NODE {
                let p = self.tree.node(parent_idx);
                (p.vars.clone(), p.inherited.clone(), p.em)
            } else {
                (None, None, base_lens.rf)
            };
            let parent_inh_ptr = parent_inherited_arc
                .as_ref()
                .map_or(0usize, |a| Arc::as_ptr(a) as usize);

            #[cfg(feature = "full")]
            let want_full = crate::full::wants_full_resolution(&self.tree, idx);
            #[cfg(feature = "full")]
            let parent_has_container = parent_idx != NO_NODE
                && self.tree.node(parent_idx).full.as_deref().is_some_and(|pf| {
                    pf.container_type != css_schema::ContainerType::Normal
                        || !pf.container_names.is_empty()
                });
            let (matched_arc, rel_states, cacheable, surface_id, tag, kind, watched_states) = {
                let node = self.tree.node(idx);
                let matched_arc = node.matched.clone();
                let mstates = matched_arc.as_ref().map_or(0u16, |m| m.states);
                let rel = self.tree.states(idx) & mstates;
                #[allow(unused_mut)]
                let mut ok = !node.flags.has(NodeFlags::HAS_INLINE_VARS)
                    && node.dir_attr == crate::node::DirAttr::Inherit;
                #[cfg(feature = "full")]
                if parent_has_container
                    || (node.env_deps & crate::node::DEP_CONTAINER) != 0
                    || node.full.as_deref().is_some_and(|f| f.inline_layout.is_some())
                    || self.sheet.as_ref().is_some_and(|s| {
                        let media_len = s.stylesheet().media.len();
                        !s.stylesheet().containers.is_empty()
                            && matched_arc
                                .as_ref()
                                .is_some_and(|m| m.conds.iter().any(|&c| usize::from(c) >= media_len))
                    })
                {
                    ok = false;
                }
                (
                    matched_arc,
                    rel,
                    ok,
                    node.surface_id,
                    node.tag,
                    node.kind,
                    u32::from(node.watched_states),
                )
            };
            let matched_ptr = matched_arc
                .as_ref()
                .map_or(0usize, |m| Arc::as_ptr(m) as usize);

            #[cfg(feature = "full")]
            let kind_key = (kind as u8) | (u8::from(want_full) << 7);
            #[cfg(not(feature = "full"))]
            let kind_key = kind as u8;

            let cache_key: CommitCacheKey = (
                matched_ptr,
                kind_key,
                rel_states,
                parent_inh_ptr,
                parent_em.to_bits(),
            );

            let hit = if cacheable {
                commit_cache.get(&cache_key).and_then(|bucket| {
                    bucket.iter().find(|entry| {
                        let matched_eq = match (&entry.matched, &matched_arc) {
                            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                            (None, None) => true,
                            _ => false,
                        };
                        let inh_eq = match (&entry.parent_inherited, &parent_inherited_arc) {
                            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                            (None, None) => true,
                            _ => false,
                        };
                        let vars_eq = match (&entry.parent_vars, &parent_vars) {
                            (Some(a), Some(b)) => a.ptr_eq(b),
                            (None, None) => true,
                            _ => false,
                        };
                        matched_eq && inh_eq && vars_eq
                    })
                })
            } else {
                None
            };

            #[cfg(feature = "full")]
            let full_res: Option<Arc<crate::resolve::FullResolution>>;
            #[cfg(feature = "full")]
            let mut cached_full_layout: Option<Rc<crate::full::CachedFullLayout>> = None;
            #[cfg(feature = "full")]
            let mut reads_container_conds = false;
            let mut deferred_cache_entry: Option<CachedNodeRes> = None;

            #[allow(unused_mut)]
            let (next_vars, next_inherited, next_em, next_env_deps, mut resolved, motion_data) =
                if let Some(cached) = hit {
                    let mut r = cached.resolved.clone();
                    r.patch.surface_id = surface_id;
                    r.patch.tag = tag;
                    r.patch.watched_states = watched_states;
                    let mut pflags = if (watched_states
                        & (NUC_RN_STATE_ACTIVE | NUC_RN_STATE_FOCUS | NUC_RN_STATE_HOVER))
                        != 0
                    {
                        NUC_RN_PATCH_FLAG_NEEDS_NON_COLLAPSABLE
                    } else {
                        0
                    };
                    if (cached.resolved.patch.flags & NUC_RN_PATCH_FLAG_HAS_IMPORTANT) != 0 {
                        pflags |= NUC_RN_PATCH_FLAG_HAS_IMPORTANT;
                    }
                    if (cached.resolved.patch.flags & NUC_RN_PATCH_FLAG_HAS_MOTION) != 0 {
                        pflags |= NUC_RN_PATCH_FLAG_HAS_MOTION
                            | NUC_RN_PATCH_FLAG_NEEDS_NON_COLLAPSABLE;
                    }
                    r.patch.flags = pflags;
                    #[cfg(feature = "full")]
                    {
                        full_res = cached.full.clone();
                        cached_full_layout = cached.full_layout.clone();
                    }
                    (
                        cached.vars.clone(),
                        Arc::clone(&cached.inherited),
                        cached.em,
                        cached.env_deps,
                        r,
                        cached.motion.clone(),
                    )
                } else {
                    #[cfg(feature = "full")]
                    {
                        reads_container_conds = self.collect_applying_rules_full(idx);
                    }
                    #[cfg(not(feature = "full"))]
                    {
                        self.scratch_rules.clear();
                        if let (Some(sheet), Some(matched)) =
                            (&self.sheet, self.tree.node(idx).matched.as_ref())
                        {
                            sheet.applying_into(
                                matched,
                                &self.media_bits,
                                self.tree.states(idx),
                                false,
                                &mut self.scratch_rules,
                            );
                        }
                    }

                    let parent_inherited_ref = parent_inherited_arc
                        .as_deref()
                        .unwrap_or(root_base_inherited);

                    let sheet_has_motion = self.motion.sheet_has_motion;
                    let track_channels = self.tree.node(idx).flags.has(NodeFlags::HAS_MOTION);
                    #[cfg(feature = "full")]
                    let parent_container_info = if parent_idx != NO_NODE {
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
                    #[cfg(feature = "full")]
                    let cq = if self.full.containers.is_empty() {
                        (None, None)
                    } else {
                        crate::full::container::container_units_for(&self.tree, idx)
                    };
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
                            track_motion_channels: track_channels,
                            #[cfg(feature = "full")]
                            container_units: cq,
                            #[cfg(feature = "full")]
                            parent_container: parent_container_info,
                            #[cfg(feature = "full")]
                            want_full,
                        };
                        resolve::resolve_node(&ctx)
                    };
                    #[cfg(feature = "full")]
                    {
                        full_res = res.full.map(Arc::new);
                    }

                    #[allow(unused_mut)]
                    let mut res_env_deps = res.env_deps;
                    #[cfg(feature = "full")]
                    if reads_container_conds {
                        res_env_deps |= crate::node::DEP_CONTAINER;
                    }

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

                    #[cfg(feature = "full")]
                    let store_in_cache = cacheable
                        && (res_env_deps & crate::node::DEP_CONTAINER) == 0
                        && full_res.as_deref().is_none_or(|fr| {
                            fr.container_type == css_schema::ContainerType::Normal
                                && !fr.reads_container_units
                                && fr.declared_motion.is_none()
                                && !fr.has_starting
                        });
                    #[cfg(not(feature = "full"))]
                    let store_in_cache = cacheable;

                    if store_in_cache {
                        deferred_cache_entry = Some(CachedNodeRes {
                            matched: matched_arc,
                            parent_inherited: parent_inherited_arc.clone(),
                            parent_vars: parent_vars.clone(),
                            vars: next_vars.clone(),
                            inherited: Arc::clone(&next_inherited),
                            em: res.em,
                            env_deps: res_env_deps,
                            resolved: res.resolved.clone(),
                            motion: res.motion.clone(),
                            #[cfg(feature = "full")]
                            full: full_res.clone(),
                            #[cfg(feature = "full")]
                            full_layout: None,
                        });
                    }

                    (
                        next_vars,
                        next_inherited,
                        res.em,
                        res_env_deps,
                        res.resolved,
                        res.motion,
                    )
                };

            let node_has_motion = self.tree.node(idx).flags.has(NodeFlags::HAS_MOTION);
            let has_motion_data = motion_data
                .as_ref()
                .is_some_and(|d| d.declared.is_some() || d.has_starting);
            #[cfg(feature = "full")]
            let is_css_view = kind.is_css_view();
            #[cfg(not(feature = "full"))]
            let is_css_view = false;
            let run_motion = !is_css_view && (node_has_motion || has_motion_data);
            let prev_self_hidden = self.is_node_effectively_hidden(idx);

            if run_motion && self.motion.has_active_txn_for(surface_id) {
                self.motion
                    .record_txn_snapshot(surface_id, tag, idx, self.tree.node(idx));
            }

            let (vars_changed, inh_changed, em_changed, prev_target) = {
                let node = self.tree.node_mut(idx);
                let vars_changed = match (&node.vars, &next_vars) {
                    (Some(a), Some(b)) => !a.ptr_eq(b) && a != b,
                    (None, None) => false,
                    _ => true,
                };
                let inh_changed = match &node.inherited {
                    Some(a) => !Arc::ptr_eq(a, &next_inherited) && **a != *next_inherited,
                    None => true,
                };
                let em_changed = node.em.to_bits() != next_em.to_bits();

                node.vars = next_vars;
                node.inherited = Some(next_inherited);
                node.em = next_em;
                node.env_deps = next_env_deps;
                let prev_target = if run_motion {
                    node.resolved.take()
                } else {
                    None
                };
                (vars_changed, inh_changed, em_changed, prev_target)
            };
            children_force_resolve = vars_changed || inh_changed || em_changed;

            #[allow(unused_mut)]
            let mut full_mode_changed = parent_yoga_changed;
            #[cfg(feature = "full")]
            if let Some(fr_arc) = full_res.as_ref() {
                let prev_native_paint = self
                    .tree
                    .node(idx)
                    .full
                    .as_deref()
                    .is_some_and(|f| f.native_paint);
                let parent_inherited_ref = parent_inherited_arc
                    .as_deref()
                    .unwrap_or(root_base_inherited);
                let (yoga_changed, is_block_candidate, new_cached_layout) = self
                    .apply_full_layout_for_commit(
                        idx,
                        fr_arc,
                        reads_container_conds,
                        cached_full_layout.as_deref(),
                    );
                if let Some(ref mut entry) = deferred_cache_entry
                    && let Some(cl) = new_cached_layout
                {
                    entry.full_layout = Some(Rc::new(cl));
                }
                if is_block_candidate && !run_motion {
                    if yoga_changed {
                        children_force_resolve = true;
                        self_yoga_changed = true;
                    }
                    deferred_block = Some(DeferredBlockCommit {
                        fr: Arc::clone(fr_arc),
                        resolved,
                        parent_inherited_arc,
                        parent_vars,
                        parent_em,
                        watched_states,
                        prev_native_paint,
                        prev_yoga: pre_yoga,
                        prev_yoga_block: pre_yoga_block,
                        full_mode_changed,
                    });
                    if let Some(entry) = deferred_cache_entry {
                        commit_cache.entry(cache_key).or_default().push(entry);
                    }
                    // Block/flow-root containers are never `display: none`.
                    if prev_self_hidden {
                        children_force_resolve = true;
                    }
                } else {
                    let (nv, hm) = self.apply_css_view_commit_paint(
                        idx,
                        fr_arc,
                        watched_states,
                        parent_inherited_ref,
                        parent_vars.as_ref(),
                        parent_em,
                        base_lens,
                    );
                    let next_native_paint = self
                        .tree
                        .node(idx)
                        .full
                        .as_deref()
                        .is_some_and(|f| f.native_paint);
                    let next_is_island_root = crate::full::is_taffy_island_root(&self.tree, idx);
                    let island_root_changed =
                        if let Some(full) = self.tree.node_mut(idx).full.as_deref_mut() {
                            let prev = full.was_island_root;
                            full.was_island_root = next_is_island_root;
                            prev != next_is_island_root
                        } else {
                            false
                        };
                    if island_root_changed {
                        full_mode_changed = true;
                        if next_is_island_root {
                            crate::full::invalidate_layout_up(&mut self.tree, idx);
                        }
                    }
                    if yoga_changed {
                        children_force_resolve = true;
                        self_yoga_changed = true;
                        full_mode_changed = true;
                    }
                    if prev_native_paint != next_native_paint {
                        full_mode_changed = true;
                    }
                    if is_css_view {
                        crate::full::paint_motion::apply_css_view_patch_flags(
                            &mut resolved.patch.flags,
                            nv,
                            hm,
                        );
                    }
                    if let Some(entry) = deferred_cache_entry {
                        commit_cache.entry(cache_key).or_default().push(entry);
                    }
                    self.commit_and_emit_node(
                        idx,
                        surface_id,
                        tag,
                        kind,
                        watched_states,
                        ancestor_hidden,
                        run_motion,
                        full_mode_changed,
                        prev_target,
                        resolved,
                        motion_data,
                        &parent_vars,
                        parent_inherited_ref,
                        parent_em,
                        base_lens,
                        emitted,
                        layout_changed,
                        cb,
                    );
                    let new_self_hidden = self.is_node_effectively_hidden(idx);
                    if prev_self_hidden != new_self_hidden {
                        children_force_resolve = true;
                    }
                }
            } else {
                if let Some(entry) = deferred_cache_entry {
                    commit_cache.entry(cache_key).or_default().push(entry);
                }
                let parent_inherited_ref = parent_inherited_arc
                    .as_deref()
                    .unwrap_or(root_base_inherited);
                self.commit_and_emit_node(
                    idx,
                    surface_id,
                    tag,
                    kind,
                    watched_states,
                    ancestor_hidden,
                    run_motion,
                    full_mode_changed,
                    prev_target,
                    resolved,
                    motion_data,
                    &parent_vars,
                    parent_inherited_ref,
                    parent_em,
                    base_lens,
                    emitted,
                    layout_changed,
                    cb,
                );

                let new_self_hidden = self.is_node_effectively_hidden(idx);
                if prev_self_hidden != new_self_hidden {
                    children_force_resolve = true;
                }
            }
            #[cfg(not(feature = "full"))]
            {
                if let Some(entry) = deferred_cache_entry {
                    commit_cache.entry(cache_key).or_default().push(entry);
                }
                let parent_inherited_ref = parent_inherited_arc
                    .as_deref()
                    .unwrap_or(root_base_inherited);
                self.commit_and_emit_node(
                    idx,
                    surface_id,
                    tag,
                    kind,
                    watched_states,
                    ancestor_hidden,
                    run_motion,
                    full_mode_changed,
                    prev_target,
                    resolved,
                    motion_data,
                    &parent_vars,
                    parent_inherited_ref,
                    parent_em,
                    base_lens,
                    emitted,
                    layout_changed,
                    cb,
                );

                let new_self_hidden = self.is_node_effectively_hidden(idx);
                if prev_self_hidden != new_self_hidden {
                    children_force_resolve = true;
                }
            }
        }

        {
            let node = self.tree.node_mut(idx);
            node.flags.clear(NodeFlags::DIRTY_MATCH);
            node.flags.clear(NodeFlags::DIRTY_RESOLVE);
            node.flags.clear(NodeFlags::DIRTY_SUBTREE);
        }

        #[cfg(feature = "full")]
        let mut walked_children = false;
        if (dirty_subtree || children_force_resolve || self_yoga_changed)
            && !self.tree.node(idx).children.is_empty()
        {
            #[cfg(feature = "full")]
            {
                walked_children = true;
            }
            #[cfg(feature = "full")]
            let next_ancestor_hidden =
                ancestor_hidden || (deferred_block.is_none() && self.is_node_effectively_hidden(idx));
            #[cfg(not(feature = "full"))]
            let next_ancestor_hidden = ancestor_hidden || self.is_node_effectively_hidden(idx);
            let kids = self.tree.node(idx).children.clone();
            for c in kids {
                self.walk_commit(
                    c,
                    children_force_resolve,
                    self_yoga_changed,
                    next_ancestor_hidden,
                    base_lens,
                    root_base_inherited,
                    commit_cache,
                    visited,
                    emitted,
                    layout_changed,
                    cb,
                );
            }
        }

        #[cfg(feature = "full")]
        {
            if self.tree.node(idx).full.is_some() && (needs_work || walked_children) {
                crate::full::update_margin_escape_flags(&mut self.tree, idx);
            }

            if let Some(mut db) = deferred_block {
                let ok_children = crate::full::can_yoga_passthrough_block_children(&self.tree, idx);
                let (tentative_yoga, tentative_yoga_block) = self
                    .tree
                    .node(idx)
                    .full
                    .as_deref()
                    .map_or((false, false), |f| (f.yoga_passthrough, f.yoga_passthrough_block));
                let flipped_post_children =
                    (tentative_yoga != ok_children) || (tentative_yoga_block != ok_children);
                if flipped_post_children {
                    if let Some(full) = self.tree.node_mut(idx).full.as_deref_mut() {
                        full.yoga_passthrough = ok_children;
                        full.yoga_passthrough_block = ok_children;
                    }
                    self.full.bump_layout_prep_gen();
                    let parent_idx = self.tree.node(idx).parent;
                    if parent_idx != NO_NODE && parent_idx != ROOT_IDX {
                        self.full.defer_layout_children(parent_idx);
                    }
                    if !ok_children {
                        self.full.defer_layout_children(idx);
                        crate::full::invalidate_layout_subtree(&mut self.tree, idx);
                    } else {
                        crate::full::invalidate_layout_up(&mut self.tree, idx);
                    }
                    // Propagate the finalized `YogaBlock <-> Taffy` decision to direct children.
                    let kids = self.tree.node(idx).children.clone();
                    for c in kids {
                        self.walk_commit(
                            c,
                            false,
                            true,
                            ancestor_hidden,
                            base_lens,
                            root_base_inherited,
                            commit_cache,
                            visited,
                            emitted,
                            layout_changed,
                            cb,
                        );
                    }
                    crate::full::update_margin_escape_flags(&mut self.tree, idx);
                }

                let parent_inherited_ref = db
                    .parent_inherited_arc
                    .as_deref()
                    .unwrap_or(root_base_inherited);
                let (nv, hm) = self.apply_css_view_commit_paint(
                    idx,
                    &db.fr,
                    db.watched_states,
                    parent_inherited_ref,
                    db.parent_vars.as_ref(),
                    db.parent_em,
                    base_lens,
                );
                let next_native_paint = self
                    .tree
                    .node(idx)
                    .full
                    .as_deref()
                    .is_some_and(|f| f.native_paint);
                let next_is_island_root = crate::full::is_taffy_island_root(&self.tree, idx);
                let island_root_changed =
                    if let Some(full) = self.tree.node_mut(idx).full.as_deref_mut() {
                        let prev = full.was_island_root;
                        full.was_island_root = next_is_island_root;
                        prev != next_is_island_root
                    } else {
                        false
                    };
                let yoga_really_changed =
                    (db.prev_yoga != ok_children) || (db.prev_yoga_block != ok_children);
                let final_mode_changed = db.full_mode_changed
                    || island_root_changed
                    || yoga_really_changed
                    || (db.prev_native_paint != next_native_paint);
                if island_root_changed && next_is_island_root {
                    crate::full::invalidate_layout_up(&mut self.tree, idx);
                }
                crate::full::paint_motion::apply_css_view_patch_flags(
                    &mut db.resolved.patch.flags,
                    nv,
                    hm,
                );

                let node = self.tree.node_mut(idx);
                let should_emit =
                    db.resolved.diff_against(node.resolved.as_deref()) || final_mode_changed;
                let is_empty = db.resolved.is_empty();
                let empty_reset_patch = if should_emit && is_empty {
                    Some(db.resolved.as_c_patch())
                } else {
                    None
                };
                node.resolved = if is_empty {
                    None
                } else {
                    Some(Box::new(db.resolved))
                };
                if should_emit {
                    *emitted += 1;
                    let c_patch = if let Some(stored) = self.tree.node(idx).resolved.as_deref() {
                        stored.as_c_patch()
                    } else {
                        empty_reset_patch.unwrap_or_default()
                    };
                    if (c_patch.changed_layout_mask | c_patch.reset_layout_mask) != 0 {
                        *layout_changed += 1;
                    }
                    cb(&c_patch);
                }
            } else if !needs_work
                && walked_children
                && self.tree.node(idx).kind.is_css_view()
                && self
                    .tree
                    .node(idx)
                    .full
                    .as_deref()
                    .is_some_and(|f| f.can_yoga_self_block)
            {
                // Reactive post-children re-check: parent itself was clean, but a direct child's
                // style or margin changed, potentially toggling `YogaBlock <-> Taffy`.
                let parent_idx = self.tree.node(idx).parent;
                let parent_is_taffy = parent_idx != NO_NODE
                    && parent_idx != ROOT_IDX
                    && self.tree.node(parent_idx).kind.is_css_view()
                    && !self
                        .tree
                        .node(parent_idx)
                        .full
                        .as_deref()
                        .is_some_and(|pf| pf.yoga_passthrough);
                let ok_children = !parent_is_taffy
                    && crate::full::can_yoga_passthrough_block_children(&self.tree, idx);
                if ok_children != pre_yoga || ok_children != pre_yoga_block {
                    // Re-resolve this node cleanly via `walk_commit(force_resolve = true)` so its
                    // paint (`NativePaint <-> CssPaint`), `was_island_root`, patch emission, and
                    // direct children all stay 100% consistent.
                    self.walk_commit(
                        idx,
                        true,
                        true,
                        ancestor_hidden,
                        base_lens,
                        root_base_inherited,
                        commit_cache,
                        visited,
                        emitted,
                        layout_changed,
                        cb,
                    );
                }
            }
        }
    }

    /// Returns the last committed (or currently animating effective) `NucRnStylePatch` for `(surface_id, tag)`.
    /// Slice pointers borrow directly from the engine's stored `ResolvedExtras`.
    pub fn get_resolved(&self, surface_id: i32, tag: i32) -> Option<NucRnStylePatch> {
        let idx = self.tree.get_idx(surface_id, tag)?;
        let node = self.tree.node(idx);
        if node.flags.has(NodeFlags::HAS_MOTION)
            && let Some(eff) = self.motion.get_effective(idx)
        {
            return Some(eff.as_c_patch());
        }
        let res = node.resolved.as_deref()?;
        Some(res.as_c_patch())
    }

    /* ---- Additive Motion API ---- */

    pub fn set_now_ms(&mut self, now_ms: f64) {
        self.motion.set_now_ms(now_ms);
    }

    pub fn motion_get_schedule(&self, now_ms: f64) -> NucRnMotionSchedule {
        #[allow(unused_mut)]
        let mut sched = self.motion.get_schedule(now_ms);
        #[cfg(feature = "full")]
        match self.full_motion_schedule() {
            crate::full::paint_motion::FullMotionWake::None => {}
            crate::full::paint_motion::FullMotionWake::Once {
                wake_ms,
                active_nodes,
            } => {
                let delay = (wake_ms - now_ms).max(0.0);
                match sched.mode {
                    crate::patch::NUC_RN_WAKE_OFF => {
                        sched.mode = crate::patch::NUC_RN_WAKE_ONCE;
                        sched.delay_ms = delay;
                    }
                    crate::patch::NUC_RN_WAKE_ONCE => {
                        sched.delay_ms = sched.delay_ms.min(delay);
                    }
                    _ => {}
                }
                sched.active_nodes += active_nodes;
            }
            crate::full::paint_motion::FullMotionWake::Continuous { active_nodes } => {
                sched.mode = crate::patch::NUC_RN_WAKE_EVERY_FRAME;
                sched.delay_ms = 0.0;
                sched.active_nodes += active_nodes;
            }
        }
        sched
    }

    pub fn motion_tick<FF, EF>(
        &mut self,
        now_ms: f64,
        mut frame_cb: FF,
        #[allow(unused_mut)] mut event_cb: EF,
    ) -> (u32, NucRnMotionSchedule)
    where
        FF: FnMut(&NucRnStylePatch, u32),
        EF: FnMut(&NucRnMotionEvent),
    {
        #[cfg(feature = "full")]
        let flipped_css_views = self.full_motion_tick(now_ms, &mut event_cb);
        #[allow(unused_mut)]
        let (mut emitted, mut sched) =
            self.motion.tick(&mut self.tree, now_ms, &mut frame_cb, &mut event_cb);
        #[cfg(feature = "full")]
        for (idx, frame_flags) in flipped_css_views {
            let node = self.tree.node(idx);
            let mut patch = node
                .resolved
                .as_deref()
                .map_or_else(NucRnStylePatch::default, ResolvedStyle::as_c_patch);
            patch.surface_id = node.surface_id;
            patch.tag = node.tag;
            patch.watched_states = u32::from(node.watched_states);
            if node.full.as_deref().is_some_and(|f| f.needs_view) {
                patch.flags |= crate::patch::NUC_RN_PATCH_FLAG_FORMS_VIEW;
            }
            frame_cb(&patch, frame_flags);
            emitted += 1;
        }
        #[cfg(feature = "full")]
        match self.full_motion_schedule() {
            crate::full::paint_motion::FullMotionWake::None => {}
            crate::full::paint_motion::FullMotionWake::Once {
                wake_ms,
                active_nodes,
            } => {
                let delay = (wake_ms - now_ms).max(0.0);
                match sched.mode {
                    crate::patch::NUC_RN_WAKE_OFF => {
                        sched.mode = crate::patch::NUC_RN_WAKE_ONCE;
                        sched.delay_ms = delay;
                    }
                    crate::patch::NUC_RN_WAKE_ONCE => {
                        sched.delay_ms = sched.delay_ms.min(delay);
                    }
                    _ => {}
                }
                sched.active_nodes += active_nodes;
            }
            crate::full::paint_motion::FullMotionWake::Continuous { active_nodes } => {
                sched.mode = crate::patch::NUC_RN_WAKE_EVERY_FRAME;
                sched.delay_ms = 0.0;
                sched.active_nodes += active_nodes;
            }
        }
        (emitted, sched)
    }

    pub fn set_node_motion_events(&mut self, surface_id: i32, tag: i32, event_mask: u32) -> bool {
        let Some(idx) = self.tree.get_idx(surface_id, tag) else {
            return false;
        };
        #[cfg(feature = "full")]
        if self.tree.node(idx).kind.is_css_view() {
            self.set_full_node_motion_events(idx, event_mask);
            return true;
        }
        self.motion
            .set_node_events(&mut self.tree, idx, event_mask);
        true
    }

    pub fn reset_node_motion(&mut self, surface_id: i32, tag: i32, flags: u32) -> i32 {
        let Some(idx) = self.tree.get_idx(surface_id, tag) else {
            return 0;
        };
        let subtree = (flags & NUC_RN_RESET_MOTION_SUBTREE) != 0;
        let emit_cancel = (flags & NUC_RN_RESET_MOTION_EMIT_CANCEL) != 0;
        #[cfg(feature = "full")]
        let count = {
            let mut targets = vec![idx];
            if subtree {
                let mut stack = self.tree.node(idx).children.clone();
                while let Some(c) = stack.pop() {
                    targets.push(c);
                    stack.extend_from_slice(&self.tree.node(c).children);
                }
            }
            let mut total = 0i32;
            for target_idx in targets {
                if self.tree.node(target_idx).kind.is_css_view() {
                    if self.reset_full_node_motion(target_idx, emit_cancel) {
                        total += 1;
                    }
                } else {
                    total += self
                        .motion
                        .reset_node(&mut self.tree, target_idx, false, emit_cancel);
                }
            }
            total
        };
        #[cfg(not(feature = "full"))]
        let count = self
            .motion
            .reset_node(&mut self.tree, idx, subtree, emit_cancel);
        if self.tree.node(idx).flags.has(NodeFlags::DIRTY_RESOLVE) {
            self.bubble_dirty_subtree(idx);
        }
        if subtree {
            let mut stack = self.tree.node(idx).children.clone();
            while let Some(c) = stack.pop() {
                if self.tree.node(c).flags.has(NodeFlags::DIRTY_RESOLVE) {
                    self.bubble_dirty_subtree(c);
                }
                stack.extend_from_slice(&self.tree.node(c).children);
            }
        }
        count
    }

    pub fn motion_begin_commit(&mut self, surface_id: i32) -> u64 {
        self.motion.begin_commit(surface_id)
    }

    pub fn motion_commit_txn(&mut self, txn_id: u64) {
        self.motion.commit_txn(txn_id);
    }

    pub fn motion_rollback_txn(&mut self, txn_id: u64) {
        self.motion.rollback_txn(&mut self.tree, txn_id);
    }

    /// Returns the `!important` masks for `(surface_id, tag)`, if any property won via `!important`.
    pub fn get_important_masks(&self, surface_id: i32, tag: i32) -> Option<NucRnImportantMasks> {
        let idx = self.tree.get_idx(surface_id, tag)?;
        let res = self.tree.node(idx).resolved.as_deref()?;
        res.important_masks()
    }

    /// Queries a computed CSS custom property on `(surface_id, tag)` (or `:root` when `surface_id == -1 && tag <= 0`).
    pub fn get_var(
        &self,
        surface_id: i32,
        tag: i32,
        name: &str,
    ) -> Option<(NucRnVarValue, Option<String>)> {
        let idx = if surface_id == NUC_RN_ALL_SURFACES && tag <= 0 {
            ROOT_IDX
        } else {
            self.tree.get_idx(surface_id, tag)?
        };
        let node = self.tree.node(idx);
        let empty = Vars::new();
        let vars = node.vars.as_ref().unwrap_or(&empty);
        let rf = self.root_font_size();
        let vals_env = to_values_env(&self.env);
        let mut lens = Lens::new(rf, &vals_env);
        lens.em = node.em;
        let prefers_dark = self.env.dark != 0;
        let dark = node
            .inherited
            .as_deref()
            .map_or(prefers_dark, |inh| css_paint::used_dark(&[], inh, prefers_dark));
        let current_color = node
            .inherited
            .as_deref()
            .map(Inherited::color)
            .filter(|c| **c != css_paint::value::StyleValue::Null)
            .unwrap_or(&css_paint::ROOT_COLOR);
        let hc = self.env.high_contrast != 0;
        resolve::eval_var(vars, name, &lens, dark, hc, current_color, &self.color_roles)
    }

    pub fn metrics(&self) -> NucRnMetrics {
        let styled_node_count = self
            .tree
            .nodes
            .iter()
            .skip(1)
            .filter(|n| n.flags.has(NodeFlags::ALIVE) && n.resolved.is_some())
            .count() as u32;
        NucRnMetrics {
            struct_size: std::mem::size_of::<NucRnMetrics>() as u32,
            surface_count: self.tree.surfaces.len() as u32,
            node_count: self.tree.by_key.len() as u32,
            styled_node_count,
            class_set_count: self.tree.classes.active_count() as u32,
            attr_node_count: self.tree.attrs.len() as u32,
            inline_var_node_count: self.tree.inline_vars.len() as u32,
            rule_count: self
                .sheet
                .as_ref()
                .map_or(0, |s| s.stylesheet().rules.len() as u32),
            total_commits: self.total_commits,
            last_commit_visited: self.last_commit_visited,
            last_commit_emitted: self.last_commit_emitted,
            last_commit_layout_changed: self.last_commit_layout_changed,
        }
    }

    /* ---- Internal invalidation helpers ---- */

    pub(crate) fn root_font_size(&self) -> f32 {
        let fs = if self.env.font_scale.is_finite() && self.env.font_scale > 0.0 {
            self.env.font_scale
        } else {
            1.0
        };
        ROOT_FONT_SIZE * fs
    }

    pub(crate) fn to_match_env(&self) -> MatchEnv {
        let mut me = MatchEnv::new(self.env.width, self.env.height);
        me.platform = self.platform;
        me.safe_area = MatchInsets {
            top: self.env.safe_area_top,
            right: self.env.safe_area_right,
            bottom: self.env.safe_area_bottom,
            left: self.env.safe_area_left,
        };
        me.keyboard = MatchInsets {
            top: 0.0,
            right: 0.0,
            bottom: self.env.keyboard_bottom,
            left: 0.0,
        };
        me.root_font_size = self.root_font_size();
        // `resolution`: the device pixel ratio (React Native's `PixelRatio`).
        me.resolution = if self.env.scale.is_finite() && self.env.scale > 0.0 {
            self.env.scale
        } else {
            f32::NAN
        };
        me.dark = self.env.dark != 0;
        me.reduced_motion = self.env.reduced_motion != 0;
        me.contrast = if self.env.high_contrast != 0 {
            Contrast::More
        } else {
            Contrast::NoPreference
        };
        me
    }

    fn mark_dirty_match(&mut self, idx: u32) {
        if idx as usize >= self.tree.nodes.len() || !self.tree.node(idx).flags.has(NodeFlags::ALIVE)
        {
            return;
        }
        let n = self.tree.node_mut(idx);
        n.flags.set(NodeFlags::DIRTY_MATCH);
        n.flags.set(NodeFlags::DIRTY_RESOLVE);
        self.bubble_dirty_subtree(idx);
    }

    pub(crate) fn mark_dirty_resolve(&mut self, idx: u32) {
        if idx as usize >= self.tree.nodes.len() || !self.tree.node(idx).flags.has(NodeFlags::ALIVE)
        {
            return;
        }
        self.tree.node_mut(idx).flags.set(NodeFlags::DIRTY_RESOLVE);
        self.bubble_dirty_subtree(idx);
    }

    fn bubble_dirty_subtree(&mut self, idx: u32) {
        let mut cur = self.tree.node(idx).parent;
        while cur != NO_NODE {
            let p = self.tree.node_mut(cur);
            if p.flags.has(NodeFlags::DIRTY_SUBTREE) {
                break;
            }
            p.flags.set(NodeFlags::DIRTY_SUBTREE);
            cur = p.parent;
        }
    }

    fn mark_subtree_dirty_match(&mut self, root: u32) {
        let mut stack = vec![root];
        while let Some(idx) = stack.pop() {
            if !self.tree.node(idx).flags.has(NodeFlags::ALIVE) {
                continue;
            }
            self.mark_dirty_match(idx);
            let kids = &self.tree.node(idx).children;
            if !kids.is_empty() {
                stack.extend_from_slice(kids);
            }
        }
    }

    fn mark_surface_subtree_dirty_match(&mut self, node: u32) {
        // Walk up to the surface root (not `:root`) and mark the surface subtree dirty.
        let mut cur = node;
        while cur != ROOT_IDX && cur != NO_NODE {
            let p = self.tree.node(cur).parent;
            if p == ROOT_IDX || p == NO_NODE {
                break;
            }
            cur = p;
        }
        self.mark_subtree_dirty_match(cur);
    }

    fn mark_ancestors_dirty_match(&mut self, start: u32) {
        let mut cur = self.tree.node(start).parent;
        while cur != NO_NODE {
            self.mark_dirty_match(cur);
            cur = self.tree.node(cur).parent;
        }
    }

    fn mark_all_dirty_match(&mut self) {
        for idx in 0..self.tree.nodes.len() {
            let n = &mut self.tree.nodes[idx];
            if n.flags.has(NodeFlags::ALIVE) {
                n.flags.set(NodeFlags::DIRTY_MATCH);
                n.flags.set(NodeFlags::DIRTY_RESOLVE);
                n.flags.set(NodeFlags::DIRTY_SUBTREE);
                n.matched = None;
            }
        }
        // Eagerly refresh `watched_states` on live nodes so `node_watched_states` is up to date.
        if self.sheet.is_some() {
            for idx in 0..self.tree.nodes.len() {
                if !self.tree.nodes[idx].flags.has(NodeFlags::ALIVE) {
                    continue;
                }
                let watched = self.compute_node_watched_states(idx as u32, 0);
                self.tree.nodes[idx].watched_states = watched;
            }
        }
    }

    fn compute_node_watched_states(&self, idx: u32, matched_states: u16) -> u16 {
        let Some(sheet) = &self.sheet else {
            return 0;
        };
        let comp = self.tree.node_component(idx);
        let classes = self.tree.node_classes(idx);
        let mut watched = to_abi_states(sheet.states_of(comp, classes) | matched_states);
        if self.disabled_attr_compounds.iter().any(|(k, cs)| {
            k.is_none_or(|k| k == comp) && cs.iter().all(|c| classes.contains(c))
        }) {
            watched |= State::DISABLED;
        }
        watched
    }

    fn mark_all_dirty_resolve(&mut self) {
        for idx in 0..self.tree.nodes.len() {
            let n = &mut self.tree.nodes[idx];
            if n.flags.has(NodeFlags::ALIVE) {
                n.flags.set(NodeFlags::DIRTY_RESOLVE);
                n.flags.set(NodeFlags::DIRTY_SUBTREE);
            }
        }
    }

    fn invalidate_structural_neighbors(&mut self, idx: u32, old_parent: u32) {
        let (structural, structural_above, reads_children, has_readers) = self
            .sheet
            .as_ref()
            .map_or((false, false, false, false), |s| {
                let c = s.complex();
                (
                    c.structural,
                    c.structural_above,
                    c.reads_children,
                    !c.readers.is_empty(),
                )
            });

        let cur_parent = self.tree.node(idx).parent;
        for (is_old, parent) in [(false, cur_parent), (true, old_parent)] {
            if is_old && parent == cur_parent {
                continue;
            }
            if parent == NO_NODE || parent == ROOT_IDX {
                continue;
            }
            if !self.tree.node(parent).flags.has(NodeFlags::ALIVE) {
                continue;
            }
            if structural || structural_above {
                let kids = self.tree.node(parent).children.clone();
                let subtree = structural_above || (reads_children && has_readers);
                for k in kids {
                    if subtree {
                        self.mark_subtree_dirty_match(k);
                    } else {
                        self.mark_dirty_match(k);
                    }
                }
            } else if reads_children {
                // Handle `:has(+ .b)` / `:has(~ .b)` on preceding siblings when a child is added/moved.
                let kids = self.tree.node(parent).children.clone();
                for k in kids {
                    if !is_old && k == idx {
                        break;
                    }
                    if has_readers {
                        self.mark_subtree_dirty_match(k);
                    } else {
                        self.mark_dirty_match(k);
                    }
                }
            }
            if reads_children {
                self.mark_dirty_match(parent);
                self.mark_ancestors_dirty_match(parent);
            }
        }
        if reads_children && (cur_parent == ROOT_IDX || old_parent == ROOT_IDX) {
            self.mark_dirty_match(ROOT_IDX);
        }
    }

    fn invalidate_parent_children_changed(&mut self, parent: u32) {
        let (structural, structural_above, reads_children, has_readers) = self
            .sheet
            .as_ref()
            .map_or((false, false, false, false), |s| {
                let c = s.complex();
                (
                    c.structural,
                    c.structural_above,
                    c.reads_children,
                    !c.readers.is_empty(),
                )
            });
        if parent != ROOT_IDX && (structural || structural_above) {
            let kids = self.tree.node(parent).children.clone();
            let subtree = structural_above || (reads_children && has_readers);
            for k in kids {
                if subtree {
                    self.mark_subtree_dirty_match(k);
                } else {
                    self.mark_dirty_match(k);
                }
            }
        } else if parent != ROOT_IDX && reads_children {
            // Handle `:has(+ .b)` / `:has(~ .b)` when a sibling is removed or moved away.
            let kids = self.tree.node(parent).children.clone();
            for k in kids {
                if has_readers {
                    self.mark_subtree_dirty_match(k);
                } else {
                    self.mark_dirty_match(k);
                }
            }
        }
        if reads_children {
            self.mark_dirty_match(parent);
            self.mark_ancestors_dirty_match(parent);
        }
    }

    fn invalidate_for_class_change(
        &mut self,
        idx: u32,
        old_classes: &[String],
        new_classes: &[String],
    ) {
        let Some(sheet) = &self.sheet else {
            return;
        };
        let mut entries: Vec<Entry> = Vec::new();
        let mut reads_children = false;
        for c in old_classes {
            if !new_classes.contains(c) {
                if sheet.class_read_by_others(c) {
                    entries.extend_from_slice(sheet.invalidation().class(c));
                }
                reads_children |= sheet.complex().reads_children;
            }
        }
        for c in new_classes {
            if !old_classes.contains(c) {
                if sheet.class_read_by_others(c) {
                    entries.extend_from_slice(sheet.invalidation().class(c));
                }
                reads_children |= sheet.complex().reads_children;
            }
        }
        if !entries.is_empty() {
            self.apply_invalidation_entries(idx, &entries);
        }
        if reads_children {
            self.mark_ancestors_dirty_match(idx);
            // Also handle `:has(+ .b)` where a preceding sibling reads this node's class.
            let parent = self.tree.node(idx).parent;
            if parent != NO_NODE && parent != ROOT_IDX {
                let kids = self.tree.node(parent).children.clone();
                for k in kids {
                    if k == idx {
                        break;
                    }
                    self.mark_dirty_match(k);
                }
            }
        }
    }

    fn invalidate_for_attr_change(&mut self, idx: u32, changed_keys: &[String]) {
        let Some(sheet) = &self.sheet else {
            return;
        };
        let mut entries: Vec<Entry> = Vec::new();
        for k in changed_keys {
            if sheet.attribute_read_by_others(k) || k == "dir" {
                entries.extend_from_slice(sheet.invalidation().attribute(k));
            }
        }
        let reads_children = sheet.complex().reads_children;
        if !entries.is_empty() {
            self.apply_invalidation_entries(idx, &entries);
        }
        if reads_children {
            self.mark_ancestors_dirty_match(idx);
            let parent = self.tree.node(idx).parent;
            if parent != NO_NODE && parent != ROOT_IDX {
                let kids = self.tree.node(parent).children.clone();
                for k in kids {
                    if k == idx {
                        break;
                    }
                    self.mark_dirty_match(k);
                }
            }
        }
    }

    /// Applies `css-match` invalidation entries rooted at changed node `origin`.
    fn apply_invalidation_entries(&mut self, origin: u32, entries: &[Entry]) {
        if entries.is_empty() {
            return;
        }
        let mut mark_subtree_reqs: Vec<css_match::Req> = Vec::new();
        let mut mark_all_subtree = false;
        let mut mark_next_sib = false;
        let mut mark_later_sibs = false;
        let mut mark_sib_subtrees = false;
        let mut mark_wide = false;

        let comp = self.tree.node_component(origin);
        let mut mark_origin = false;

        for e in entries {
            // Note: `origin` may have just lost a class/attr, so we check component constraint only.
            if let Some(req_comp) = e.reader.component
                && req_comp != comp
            {
                continue;
            }
            match e.reach {
                Reach::Own => {
                    mark_origin = true;
                }
                Reach::Subtree => {
                    if e.subject.is_any() {
                        mark_all_subtree = true;
                    } else {
                        mark_subtree_reqs.push(e.subject.clone());
                    }
                }
                Reach::Siblings { next, subtree } => {
                    if next {
                        mark_next_sib = true;
                    } else {
                        mark_later_sibs = true;
                    }
                    if subtree {
                        mark_sib_subtrees = true;
                    }
                }
                Reach::Wide => {
                    mark_wide = true;
                }
            }
        }

        if mark_origin {
            self.mark_dirty_match(origin);
        }

        if mark_wide {
            self.mark_subtree_dirty_match(origin);
            let parent = self.tree.node(origin).parent;
            if parent != NO_NODE && parent != ROOT_IDX {
                let kids = self.tree.node(parent).children.clone();
                for k in kids {
                    self.mark_subtree_dirty_match(k);
                }
            }
            return;
        }

        if mark_all_subtree {
            let kids = self.tree.node(origin).children.clone();
            for k in kids {
                self.mark_subtree_dirty_match(k);
            }
        } else if !mark_subtree_reqs.is_empty() {
            let mut stack: Vec<u32> = self.tree.node(origin).children.clone();
            while let Some(c) = stack.pop() {
                if !self.tree.node(c).flags.has(NodeFlags::ALIVE) {
                    continue;
                }
                let c_comp = self.tree.node_component(c);
                let c_cls = self.tree.node_classes(c);
                let c_attrs = self.tree.node_attrs(c);
                if mark_subtree_reqs
                    .iter()
                    .any(|req| req.fits(c_comp, c_cls, c_attrs))
                {
                    self.mark_dirty_match(c);
                }
                let kids = &self.tree.node(c).children;
                if !kids.is_empty() {
                    stack.extend_from_slice(kids);
                }
            }
        }

        if (mark_next_sib || mark_later_sibs)
            && !self.tree.node(origin).flags.has(NodeFlags::IS_SURFACE_ROOT)
        {
            let parent = self.tree.node(origin).parent;
            if parent != NO_NODE && parent != ROOT_IDX {
                let kids = self.tree.node(parent).children.clone();
                if let Some(pos) = kids.iter().position(|&k| k == origin) {
                    let tail = if mark_later_sibs {
                        &kids[pos + 1..]
                    } else if pos + 1 < kids.len() {
                        &kids[pos + 1..pos + 2]
                    } else {
                        &[]
                    };
                    for &sib in tail {
                        if mark_sib_subtrees {
                            self.mark_subtree_dirty_match(sib);
                        } else {
                            self.mark_dirty_match(sib);
                        }
                    }
                }
            }
        }
    }

    fn collect_focus_within_changes(&mut self, start: u32, changes: &mut Vec<(u32, u16)>) {
        let mut cur = start;
        while cur != NO_NODE && cur != ROOT_IDX {
            if !self.tree.node(cur).flags.has(NodeFlags::ALIVE) {
                break;
            }
            let has_fw = (self.tree.node(cur).states & State::FOCUSED) != 0
                || self.tree.node(cur).children.iter().any(|&c| {
                    self.tree.node(c).flags.has(NodeFlags::ALIVE)
                        && (self.tree.node(c).states & State::FOCUS_WITHIN) != 0
                });
            let had_fw = (self.tree.node(cur).states & State::FOCUS_WITHIN) != 0;
            if has_fw == had_fw {
                break;
            }
            if has_fw {
                self.tree.node_mut(cur).states |= State::FOCUS_WITHIN;
            } else {
                self.tree.node_mut(cur).states &= !State::FOCUS_WITHIN;
            }
            if let Some(entry) = changes.iter_mut().find(|(id, _)| *id == cur) {
                entry.1 |= State::FOCUS_WITHIN;
            } else {
                changes.push((cur, State::FOCUS_WITHIN));
            }
            cur = self.tree.node(cur).parent;
        }
    }

    fn recompute_focus_within_up(&mut self, start: u32) {
        if start == NO_NODE || start == ROOT_IDX {
            return;
        }
        let mut changes = Vec::new();
        self.collect_focus_within_changes(start, &mut changes);
        self.invalidate_state_changes(&changes);
    }
}

#[inline]
fn to_abi_states(raw: u16) -> u16 {
    let mut out = raw & ABI_STATE_MASK;
    if (raw & State::ENABLED) != 0 {
        out |= State::DISABLED;
    }
    out
}

pub(crate) fn to_values_env(env: &NucRnEnvironment) -> ValuesEnv {
    ValuesEnv {
        width: env.width,
        height: env.height,
        safe_area: ValuesInsets {
            top: env.safe_area_top,
            right: env.safe_area_right,
            bottom: env.safe_area_bottom,
            left: env.safe_area_left,
        },
        keyboard_bottom: env.keyboard_bottom,
    }
}

fn compute_sheet_state_info(sheet: &Sheet) -> (u32, bool, Vec<DisabledAttrCompound>) {
    fn collect_sel(
        sel: &Selector,
        same: Option<(Option<ComponentId>, &[String])>,
        depth: u32,
        acc: &mut u16,
        disabled_compounds: &mut Vec<DisabledAttrCompound>,
    ) {
        if depth > Selector::MAX_NESTING {
            return;
        }
        let compounds =
            std::iter::once((&sel.subject, same)).chain(sel.rest.iter().map(|(_, c)| (c, None)));
        for (c, same_outer) in compounds {
            *acc |= c.states;
            let mut component = c.component;
            let mut classes = c.classes.clone();
            if let Some((k, cs)) = same_outer {
                component = component.or(k);
                classes.extend(cs.iter().filter(|x| !c.classes.contains(x)).cloned());
            }
            let has_disabled_attr = c.pseudo.iter().filter_map(|p| p.known()).any(|p| {
                matches!(p, Pseudo::Attr(a) if a.name.eq_ignore_ascii_case("disabled"))
            });
            if has_disabled_attr {
                let entry = (component, classes.clone());
                if !disabled_compounds.contains(&entry) {
                    disabled_compounds.push(entry);
                }
            }
            for p in c.pseudo.iter().filter_map(|p| p.known()) {
                match p {
                    Pseudo::Not(l) | Pseudo::Is(l) | Pseudo::Where(l) => {
                        for s in l {
                            collect_sel(
                                s,
                                Some((component, &classes)),
                                depth + 1,
                                acc,
                                disabled_compounds,
                            );
                        }
                    }
                    Pseudo::Has(l) => {
                        for r in l {
                            collect_sel(&r.selector, None, depth + 1, acc, disabled_compounds);
                        }
                    }
                    Pseudo::NthChild(n)
                    | Pseudo::NthLastChild(n)
                    | Pseudo::NthOfType(n)
                    | Pseudo::NthLastOfType(n) => {
                        for s in n.of.iter().flatten() {
                            collect_sel(s, None, depth + 1, acc, disabled_compounds);
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    let mut bits = 0u16;
    let mut disabled_compounds = Vec::new();
    for r in &sheet.stylesheet().rules {
        collect_sel(&r.selector, None, 0, &mut bits, &mut disabled_compounds);
    }
    let reads_disabled_attr = !disabled_compounds.is_empty();
    let mut out = u32::from(to_abi_states(bits));
    if reads_disabled_attr {
        out |= NUC_RN_STATE_DISABLED;
    }
    (out, reads_disabled_attr, disabled_compounds)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ComponentKind;
    use css_compiler::TargetProfile;

    #[test]
    fn default_engine_uses_the_build_target() {
        let expected = match std::env::consts::OS {
            "tvos" | "visionos" => Platform::Ios,
            os => Platform::from_name(os).unwrap_or(Platform::Web),
        };
        assert_eq!(NucRnEngine::new().to_match_env().platform, expected);
    }

    #[test]
    fn platform_media_follows_rn_target() {
        let css = r#"
            .probe { opacity: 0.25 }
            @media (platform: ios) { .ios { opacity: 0.5 } }
            @media (platform: android) { .android { opacity: 0.5 } }
            @media (platform: ios), (platform: android) { .native { opacity: 0.5 } }
            @media (platform: web) { .web { opacity: 0.5 } }
            @media (prefers-color-scheme: dark) { .theme { opacity: 0.5 } }
        "#;

        for profile in [TargetProfile::RnLite, TargetProfile::RnFull] {
            let compile = |css: &str| {
                let compiled = css_compiler::compile_for(&[("test.css", css)], profile).unwrap();
                assert!(compiled.warnings.is_empty(), "{:?}", compiled.warnings);
                postcard::to_allocvec(&compiled.sheet).unwrap()
            };
            let sheet = compile(css);
            let replacement = compile(&css.replace("0.5", "0.75"));
            for platform in [Platform::Android, Platform::Ios] {
                let mut engine = NucRnEngine { platform, ..NucRnEngine::new() };
                engine.set_stylesheet(&sheet).unwrap();
                let cases = ["ios", "android", "native", "web", "theme"];
                for (i, class) in cases.iter().enumerate() {
                    let classes = format!("probe {class}");
                    engine.upsert_node(1, i as i32 + 1, 0, ComponentKind::View as u32, &classes, &[], &[]);
                }
                let check = |engine: &mut NucRnEngine, dark: bool, active: f32| {
                    engine.commit(1, |_| {});
                    let matches = [platform == Platform::Ios, platform == Platform::Android, true, false, dark];
                    for (i, (class, applies)) in cases.iter().zip(matches).enumerate() {
                        let patch = engine.get_resolved(1, i as i32 + 1).unwrap();
                        assert_eq!(
                            patch.opacity,
                            if applies { active } else { 0.25 },
                            "{profile:?} {platform:?} {class} dark={dark}"
                        );
                    }
                };
                check(&mut engine, false, 0.5);
                engine.set_environment(NucRnEnvironment { dark: 1, ..Default::default() });
                check(&mut engine, true, 0.5);
                engine.set_stylesheet(&replacement).unwrap();
                check(&mut engine, true, 0.75);
                engine.set_environment(NucRnEnvironment::default());
                check(&mut engine, false, 0.75);
            }
        }
    }
}
