//! Dense node arena with virtual `:root` (index 0), `SurfaceId` partitioning,
//! and `css_match::MatchTree` implementation.

use css_match::{FxHashMap, MatchTree, Place, Position, Siblings, own_bloom_with};
use css_schema::catalog::component;
use css_schema::{ComponentId, CustomDecl, State};
use css_vars::parse_components;

use crate::node::{ClassPool, ComponentKind, DirAttr, NO_NODE, NodeFlags, RnNode};

/// Virtual `:root` node index in `Tree::nodes`.
pub const ROOT_IDX: u32 = 0;

/// What changed during an `upsert_node` call.
#[derive(Debug, Default)]
pub struct UpsertOutcome {
    pub idx: u32,
    pub changed: bool,
    pub is_new: bool,
    pub parent_changed: bool,
    pub old_parent: u32,
    pub kind_changed: bool,
    pub classes_changed: bool,
    pub old_classes: Vec<String>,
    pub attrs_changed: bool,
    pub changed_attr_keys: Vec<String>,
    pub dir_changed: bool,
    pub inline_vars_changed: bool,
    pub class_slot_freed: bool,
}

/// What changed during a `set_children` call.
#[derive(Debug)]
pub struct SetChildrenOutcome {
    pub parent_idx: u32,
    pub moved_children: Vec<u32>,
    pub old_parents: Vec<u32>,
}

/// Stored attribute pairs `(lowercase_key, value)` per node.
pub type AttrList = Box<[(Box<str>, Box<str>)]>;

/// Multi-surface node tree sharing a single virtual `:root`.
#[derive(Debug)]
pub struct Tree {
    pub nodes: Vec<RnNode>,
    pub surface_slots: Vec<u32>,
    pub free: Vec<u32>,
    pub by_key: FxHashMap<(i32, i32), u32>,
    pub surfaces: FxHashMap<i32, Vec<u32>>,
    pub classes: ClassPool,
    pub attrs: FxHashMap<u32, AttrList>,
    pub inline_vars: FxHashMap<u32, Box<[CustomDecl]>>,
    pub siblings: Siblings<u32>,
}

impl Default for Tree {
    fn default() -> Self {
        Self::new()
    }
}

impl Tree {
    pub fn new() -> Self {
        let mut root = RnNode {
            tag: 0,
            surface_id: -1,
            parent: NO_NODE,
            kind: ComponentKind::View,
            own_bloom: own_bloom_with(component::HTML, &[], &[]),
            ..RnNode::default()
        };
        root.flags.set(NodeFlags::ALIVE);
        root.flags.set(NodeFlags::DIRTY_MATCH);
        root.flags.set(NodeFlags::DIRTY_RESOLVE);
        Self {
            nodes: vec![root],
            surface_slots: vec![NO_NODE],
            free: Vec::new(),
            by_key: FxHashMap::default(),
            surfaces: FxHashMap::default(),
            classes: ClassPool::new(),
            attrs: FxHashMap::default(),
            inline_vars: FxHashMap::default(),
            siblings: Siblings::new(),
        }
    }

    #[inline]
    pub fn get_idx(&self, surface_id: i32, tag: i32) -> Option<u32> {
        self.by_key.get(&(surface_id, tag)).copied()
    }

    #[inline]
    pub fn node(&self, idx: u32) -> &RnNode {
        &self.nodes[idx as usize]
    }

    #[inline]
    pub fn node_mut(&mut self, idx: u32) -> &mut RnNode {
        &mut self.nodes[idx as usize]
    }

    #[inline]
    pub fn node_classes(&self, idx: u32) -> &[String] {
        self.classes.get(self.nodes[idx as usize].class_set)
    }

    #[inline]
    pub fn node_attrs(&self, idx: u32) -> &[(Box<str>, Box<str>)] {
        if self.nodes[idx as usize].flags.has(NodeFlags::HAS_ATTRS) {
            self.attrs.get(&idx).map_or(&[], |b| &**b)
        } else {
            &[]
        }
    }

    #[inline]
    pub fn node_inline_vars(&self, idx: u32) -> &[CustomDecl] {
        if self.nodes[idx as usize]
            .flags
            .has(NodeFlags::HAS_INLINE_VARS)
        {
            self.inline_vars.get(&idx).map_or(&[], |b| &**b)
        } else {
            &[]
        }
    }

    #[inline]
    pub fn node_component(&self, idx: u32) -> ComponentId {
        if idx == ROOT_IDX {
            component::HTML
        } else {
            self.nodes[idx as usize].kind.to_component_id()
        }
    }

    /// Returns `true` if `ancestor` is `node` itself or an ancestor of `node`.
    pub fn is_ancestor(&self, ancestor: u32, mut node: u32) -> bool {
        let mut steps = 0usize;
        let limit = self.nodes.len();
        while node != NO_NODE && steps <= limit {
            if node == ancestor {
                return true;
            }
            node = self.nodes[node as usize].parent;
            steps += 1;
        }
        false
    }

    /// Recomputes `own_bloom` for `idx` and propagates `ancestor_bloom` down its subtree if changed.
    pub fn refresh_bloom(&mut self, idx: u32) {
        let comp = self.node_component(idx);
        let new_own = {
            let cls = self.classes.get(self.nodes[idx as usize].class_set);
            let attrs = if self.nodes[idx as usize].flags.has(NodeFlags::HAS_ATTRS) {
                self.attrs.get(&idx).map_or(&[][..], |b| &**b)
            } else {
                &[]
            };
            own_bloom_with(comp, cls, attrs)
        };
        let parent_idx = self.nodes[idx as usize].parent;
        let new_anc = if parent_idx == NO_NODE {
            [0; 4]
        } else {
            let p = &self.nodes[parent_idx as usize];
            or_bloom(p.ancestor_bloom, p.own_bloom)
        };
        let node = &mut self.nodes[idx as usize];
        let own_changed = node.own_bloom != new_own;
        let anc_changed = node.ancestor_bloom != new_anc;
        node.own_bloom = new_own;
        node.ancestor_bloom = new_anc;
        if own_changed || anc_changed {
            self.propagate_ancestor_bloom(idx);
        }
    }

    fn propagate_ancestor_bloom(&mut self, start: u32) {
        let mut stack: Vec<u32> = self.nodes[start as usize].children.clone();
        while let Some(child) = stack.pop() {
            let parent = self.nodes[child as usize].parent;
            if parent == NO_NODE {
                continue;
            }
            let p = &self.nodes[parent as usize];
            let new_anc = or_bloom(p.ancestor_bloom, p.own_bloom);
            let c = &mut self.nodes[child as usize];
            if c.ancestor_bloom != new_anc {
                c.ancestor_bloom = new_anc;
                stack.extend_from_slice(&c.children);
            }
        }
    }

    /// Recomputes `is_rtl_tree` at `start` and propagates down to descendants with `DirAttr::Inherit`.
    pub fn propagate_dir(&mut self, start: u32) -> bool {
        let new_rtl = self.compute_is_rtl(start);
        if self.nodes[start as usize].is_rtl_tree == new_rtl {
            return false;
        }
        self.nodes[start as usize].is_rtl_tree = new_rtl;
        let mut stack: Vec<u32> = self.nodes[start as usize].children.clone();
        while let Some(child) = stack.pop() {
            let (dir_attr, parent) = {
                let c = &self.nodes[child as usize];
                (c.dir_attr, c.parent)
            };
            if dir_attr != DirAttr::Inherit {
                continue;
            }
            let parent_rtl = if parent == NO_NODE {
                false
            } else {
                self.nodes[parent as usize].is_rtl_tree
            };
            let c = &mut self.nodes[child as usize];
            if c.is_rtl_tree != parent_rtl {
                c.is_rtl_tree = parent_rtl;
                stack.extend_from_slice(&c.children);
            }
        }
        true
    }

    fn compute_is_rtl(&self, idx: u32) -> bool {
        let node = &self.nodes[idx as usize];
        match node.dir_attr {
            DirAttr::Rtl => true,
            DirAttr::Ltr => false,
            DirAttr::Inherit => {
                if node.parent == NO_NODE {
                    false
                } else {
                    self.nodes[node.parent as usize].is_rtl_tree
                }
            }
        }
    }

    /// Detaches `child` from `old_parent`'s child list and refreshes sibling indices.
    fn detach_from_parent(&mut self, old_parent: u32, child: u32) {
        if old_parent == NO_NODE {
            return;
        }
        let hint = self.nodes[child as usize].sibling_index as usize;
        let kids = &mut self.nodes[old_parent as usize].children;
        let pos = if kids.get(hint) == Some(&child) {
            Some(hint)
        } else {
            kids.iter().position(|&c| c == child)
        };
        if let Some(pos) = pos {
            if pos + 1 == kids.len() {
                kids.pop();
            } else {
                kids.remove(pos);
                let len = self.nodes[old_parent as usize].children.len();
                for i in pos..len {
                    let c = self.nodes[old_parent as usize].children[i];
                    self.nodes[c as usize].sibling_index = i as u32;
                }
            }
            self.siblings.forget(old_parent);
        }
    }

    /// Appends a freshly allocated `child` to `new_parent`'s child list in O(1).
    fn attach_new_to_parent(&mut self, new_parent: u32, child: u32) {
        if new_parent == NO_NODE {
            return;
        }
        let kids = &mut self.nodes[new_parent as usize].children;
        let pos = kids.len() as u32;
        kids.push(child);
        self.nodes[child as usize].sibling_index = pos;
        self.siblings.appended(new_parent);
    }

    /// Appends `child` to `new_parent`'s child list if not already present.
    fn attach_to_parent(&mut self, new_parent: u32, child: u32) {
        if new_parent == NO_NODE {
            return;
        }
        let hint = self.nodes[child as usize].sibling_index as usize;
        let kids = &mut self.nodes[new_parent as usize].children;
        if kids.get(hint) == Some(&child) {
            return;
        }
        if !kids.contains(&child) {
            let pos = kids.len() as u32;
            kids.push(child);
            self.nodes[child as usize].sibling_index = pos;
            self.siblings.appended(new_parent);
        }
    }

    /// Sets `:root` classes. Returns `(changed, old_classes, class_slot_freed)`.
    pub fn set_root_classes(&mut self, class_name: &str) -> (bool, Vec<String>, bool) {
        let old_id = self.nodes[ROOT_IDX as usize].class_set;
        if self.classes.matches_str(old_id, class_name) {
            return (false, Vec::new(), false);
        }
        let old_classes = self.classes.get(old_id).to_vec();
        let new_id = self.classes.intern_str(class_name);
        let freed = self.classes.release(old_id);
        self.nodes[ROOT_IDX as usize].class_set = new_id;
        self.refresh_bloom(ROOT_IDX);
        (true, old_classes, freed)
    }

    /// Sets or removes an attribute on `:root`. Returns `(changed, dir_changed)`.
    pub fn set_root_attr(&mut self, key: &str, val: Option<&str>) -> (bool, bool) {
        let key_lower = key.to_ascii_lowercase();
        let mut list: Vec<(Box<str>, Box<str>)> = self
            .attrs
            .get(&ROOT_IDX)
            .map(|b| b.to_vec())
            .unwrap_or_default();

        let existing = list.iter().position(|(k, _)| &**k == key_lower.as_str());
        let changed = match (existing, val) {
            (Some(pos), Some(v)) => {
                if &*list[pos].1 == v {
                    false
                } else {
                    list[pos].1 = v.into();
                    true
                }
            }
            (Some(pos), None) => {
                list.remove(pos);
                true
            }
            (None, Some(v)) => {
                list.push((key_lower.as_str().into(), v.into()));
                list.sort_by(|a, b| a.0.cmp(&b.0));
                true
            }
            (None, None) => false,
        };
        if !changed {
            return (false, false);
        }

        if list.is_empty() {
            self.attrs.remove(&ROOT_IDX);
            self.nodes[ROOT_IDX as usize]
                .flags
                .clear(NodeFlags::HAS_ATTRS);
        } else {
            self.attrs.insert(ROOT_IDX, list.into_boxed_slice());
            self.nodes[ROOT_IDX as usize]
                .flags
                .set(NodeFlags::HAS_ATTRS);
        }

        let dir_changed = if key_lower == "dir" {
            let new_dir = val.map_or(DirAttr::Inherit, DirAttr::from_attr);
            let changed_dir = self.nodes[ROOT_IDX as usize].dir_attr != new_dir;
            self.nodes[ROOT_IDX as usize].dir_attr = new_dir;
            if changed_dir {
                self.propagate_dir(ROOT_IDX);
            }
            changed_dir
        } else {
            false
        };

        self.refresh_bloom(ROOT_IDX);
        (true, dir_changed)
    }

    /// Sets or removes an inline custom property (`--*`) on `:root`. Returns `true` if changed.
    pub fn set_root_var(&mut self, name: &str, val: Option<&str>) -> bool {
        if !name.starts_with("--") {
            return false;
        }
        let mut list: Vec<CustomDecl> = self
            .inline_vars
            .get(&ROOT_IDX)
            .map(|b| b.to_vec())
            .unwrap_or_default();
        let existing = list.iter().position(|d| d.name == name);
        let changed = match (existing, val) {
            (Some(pos), Some(v)) => {
                let Ok(parsed) = parse_components(v) else {
                    return false;
                };
                if list[pos].value == parsed {
                    false
                } else {
                    list[pos].value = parsed;
                    true
                }
            }
            (Some(pos), None) => {
                list.remove(pos);
                true
            }
            (None, Some(v)) => {
                let Ok(parsed) = parse_components(v) else {
                    return false;
                };
                list.push(CustomDecl {
                    name: name.to_owned(),
                    value: parsed,
                });
                list.sort_by(|a, b| a.name.cmp(&b.name));
                true
            }
            (None, None) => false,
        };
        if !changed {
            return false;
        }
        if list.is_empty() {
            self.inline_vars.remove(&ROOT_IDX);
            self.nodes[ROOT_IDX as usize]
                .flags
                .clear(NodeFlags::HAS_INLINE_VARS);
        } else {
            self.inline_vars.insert(ROOT_IDX, list.into_boxed_slice());
            self.nodes[ROOT_IDX as usize]
                .flags
                .set(NodeFlags::HAS_INLINE_VARS);
        }
        true
    }

    /// Inserts or updates a node in `(surface_id, tag)`.
    /// Strictly idempotent: identical inputs return `outcome.changed == false` without touching dirty flags.
    #[allow(clippy::too_many_arguments)]
    pub fn upsert_node(
        &mut self,
        surface_id: i32,
        tag: i32,
        parent_tag: i32,
        component_kind: u32,
        class_name: &str,
        attrs_in: &[(&str, &str)],
        inline_vars_in: &[(&str, &str)],
    ) -> UpsertOutcome {
        let kind = ComponentKind::from_u32(component_kind);
        let existing_idx = self.get_idx(surface_id, tag);
        let (target_parent, is_surface_root) = if parent_tag <= 0 {
            (ROOT_IDX, true)
        } else if let Some(p_idx) = self.get_idx(surface_id, parent_tag) {
            if let Some(idx) = existing_idx
                && self.is_ancestor(idx, p_idx)
            {
                // Reject self-parent or ancestor->descendant cycle: preserve current parent.
                let cur_p = self.nodes[idx as usize].parent;
                let cur_root = self.nodes[idx as usize]
                    .flags
                    .has(NodeFlags::IS_SURFACE_ROOT);
                (cur_p, cur_root)
            } else {
                (p_idx, false)
            }
        } else {
            (ROOT_IDX, true)
        };

        let norm_attrs = normalize_attrs(attrs_in);
        let norm_vars = normalize_inline_vars(inline_vars_in);

        if let Some(idx) = existing_idx {
            let existing_parent = self.nodes[idx as usize].parent;
            let existing_kind = self.nodes[idx as usize].kind;
            let existing_class_set = self.nodes[idx as usize].class_set;
            let classes_same = self.classes.matches_str(existing_class_set, class_name);
            let attrs_same = self.node_attrs(idx) == norm_attrs.as_slice();
            let vars_same = self.node_inline_vars(idx) == norm_vars.as_slice();
            let parent_same = existing_parent == target_parent
                && self.nodes[idx as usize]
                    .flags
                    .has(NodeFlags::IS_SURFACE_ROOT)
                    == is_surface_root;

            if parent_same && existing_kind == kind && classes_same && attrs_same && vars_same {
                return UpsertOutcome {
                    idx,
                    changed: false,
                    ..UpsertOutcome::default()
                };
            }

            let mut out = UpsertOutcome {
                idx,
                changed: true,
                is_new: false,
                parent_changed: !parent_same,
                old_parent: existing_parent,
                kind_changed: existing_kind != kind,
                classes_changed: !classes_same,
                attrs_changed: !attrs_same,
                inline_vars_changed: !vars_same,
                ..UpsertOutcome::default()
            };

            if out.parent_changed {
                self.detach_from_parent(existing_parent, idx);
                self.nodes[idx as usize].parent = target_parent;
                self.nodes[idx as usize]
                    .flags
                    .set_to(NodeFlags::IS_SURFACE_ROOT, is_surface_root);
                self.attach_to_parent(target_parent, idx);
            }

            if out.kind_changed {
                self.nodes[idx as usize].kind = kind;
            }

            if out.classes_changed {
                out.old_classes = self.classes.get(existing_class_set).to_vec();
                let new_id = self.classes.intern_str(class_name);
                out.class_slot_freed = self.classes.release(existing_class_set);
                self.nodes[idx as usize].class_set = new_id;
            }

            if out.attrs_changed {
                let old_attrs = self.node_attrs(idx);
                out.changed_attr_keys = diff_attr_keys(old_attrs, &norm_attrs);
                let new_dir = extract_dir_attr(&norm_attrs);
                let old_dir = self.nodes[idx as usize].dir_attr;
                if norm_attrs.is_empty() {
                    self.attrs.remove(&idx);
                    self.nodes[idx as usize].flags.clear(NodeFlags::HAS_ATTRS);
                } else {
                    self.attrs.insert(idx, norm_attrs.into_boxed_slice());
                    self.nodes[idx as usize].flags.set(NodeFlags::HAS_ATTRS);
                }
                if new_dir != old_dir {
                    self.nodes[idx as usize].dir_attr = new_dir;
                    out.dir_changed = self.propagate_dir(idx);
                }
            } else if out.parent_changed {
                out.dir_changed = self.propagate_dir(idx);
            }

            if out.inline_vars_changed {
                if norm_vars.is_empty() {
                    self.inline_vars.remove(&idx);
                    self.nodes[idx as usize]
                        .flags
                        .clear(NodeFlags::HAS_INLINE_VARS);
                } else {
                    self.inline_vars.insert(idx, norm_vars.into_boxed_slice());
                    self.nodes[idx as usize]
                        .flags
                        .set(NodeFlags::HAS_INLINE_VARS);
                }
            }

            if out.parent_changed || out.kind_changed || out.classes_changed || out.attrs_changed {
                self.refresh_bloom(idx);
            }

            return out;
        }

        // Allocate a new node slot.
        let idx = if let Some(slot) = self.free.pop() {
            let next_gen = self.nodes[slot as usize].generation.wrapping_add(1);
            self.nodes[slot as usize] = RnNode {
                generation: next_gen,
                ..RnNode::default()
            };
            self.surface_slots[slot as usize] = NO_NODE;
            slot
        } else {
            let slot = self.nodes.len() as u32;
            self.nodes.push(RnNode::default());
            self.surface_slots.push(NO_NODE);
            slot
        };

        let class_set = self.classes.intern_str(class_name);
        let dir_attr = extract_dir_attr(&norm_attrs);
        let has_attrs = !norm_attrs.is_empty();
        let has_vars = !norm_vars.is_empty();

        {
            let node = &mut self.nodes[idx as usize];
            node.tag = tag;
            node.surface_id = surface_id;
            node.parent = target_parent;
            node.class_set = class_set;
            node.kind = kind;
            node.dir_attr = dir_attr;
            node.flags.set(NodeFlags::ALIVE);
            node.flags.set(NodeFlags::DIRTY_MATCH);
            node.flags.set(NodeFlags::DIRTY_RESOLVE);
            node.flags.set_to(NodeFlags::HAS_ATTRS, has_attrs);
            node.flags.set_to(NodeFlags::HAS_INLINE_VARS, has_vars);
            node.flags
                .set_to(NodeFlags::IS_SURFACE_ROOT, is_surface_root);
        }

        if has_attrs {
            self.attrs.insert(idx, norm_attrs.into_boxed_slice());
        }
        if has_vars {
            self.inline_vars.insert(idx, norm_vars.into_boxed_slice());
        }

        self.by_key.insert((surface_id, tag), idx);
        let surf_list = self.surfaces.entry(surface_id).or_default();
        let surface_slot = surf_list.len() as u32;
        surf_list.push(idx);
        self.surface_slots[idx as usize] = surface_slot;
        self.attach_new_to_parent(target_parent, idx);
        let is_rtl = self.compute_is_rtl(idx);
        self.nodes[idx as usize].is_rtl_tree = is_rtl;
        self.refresh_bloom(idx);

        UpsertOutcome {
            idx,
            changed: true,
            is_new: true,
            parent_changed: true,
            old_parent: NO_NODE,
            kind_changed: true,
            classes_changed: class_set != 0,
            attrs_changed: has_attrs,
            dir_changed: is_rtl,
            inline_vars_changed: has_vars,
            ..UpsertOutcome::default()
        }
    }

    /// Replaces the ordered child list of `(surface_id, parent_tag)`.
    /// Returns `Some(SetChildrenOutcome)` if the child list actually changed.
    pub fn set_children(
        &mut self,
        surface_id: i32,
        parent_tag: i32,
        child_tags: &[i32],
    ) -> Option<SetChildrenOutcome> {
        let parent_idx = self.get_idx(surface_id, parent_tag)?;
        let mut new_children: Vec<u32> = Vec::with_capacity(child_tags.len());
        let mut new_set: Option<FxHashMap<u32, ()>> = if child_tags.len() > 16 {
            Some(FxHashMap::with_capacity_and_hasher(
                child_tags.len(),
                Default::default(),
            ))
        } else {
            None
        };
        for &ctag in child_tags {
            if let Some(cidx) = self.get_idx(surface_id, ctag)
                && cidx != parent_idx
                && !self.is_ancestor(cidx, parent_idx)
            {
                let is_unique = match &mut new_set {
                    Some(set) => set.insert(cidx, ()).is_none(),
                    None => !new_children.contains(&cidx),
                };
                if is_unique {
                    new_children.push(cidx);
                }
            }
        }
        if self.nodes[parent_idx as usize].children == new_children {
            return None;
        }

        // Detach children that are moving from another parent into `parent_idx`.
        let mut moved_children: Vec<u32> = Vec::new();
        let mut old_parents: Vec<u32> = Vec::new();
        for &cidx in &new_children {
            let old_p = self.nodes[cidx as usize].parent;
            if old_p != parent_idx {
                moved_children.push(cidx);
                if old_p != NO_NODE && !old_parents.contains(&old_p) {
                    old_parents.push(old_p);
                }
                self.detach_from_parent(old_p, cidx);
            }
        }

        // Any old child not in `new_children` becomes detached (parent = NO_NODE) until reparented or removed.
        let old_children = std::mem::take(&mut self.nodes[parent_idx as usize].children);
        if new_set.is_none() && old_children.len() > 16 {
            let mut set =
                FxHashMap::with_capacity_and_hasher(new_children.len(), Default::default());
            for &cidx in &new_children {
                set.insert(cidx, ());
            }
            new_set = Some(set);
        }
        for old_c in &old_children {
            let still_present = match &new_set {
                Some(set) => set.contains_key(old_c),
                None => new_children.contains(old_c),
            };
            if !still_present && self.nodes[*old_c as usize].parent == parent_idx {
                self.nodes[*old_c as usize].parent = NO_NODE;
            }
        }

        for (pos, &cidx) in new_children.iter().enumerate() {
            let c = &mut self.nodes[cidx as usize];
            c.parent = parent_idx;
            c.sibling_index = pos as u32;
            c.flags.clear(NodeFlags::IS_SURFACE_ROOT);
        }
        self.nodes[parent_idx as usize].children = new_children;
        self.siblings.forget(parent_idx);

        // Only children whose parent changed can have new ancestor_bloom or inherited dir.
        for &cidx in &moved_children {
            self.refresh_bloom(cidx);
            self.propagate_dir(cidx);
        }

        Some(SetChildrenOutcome {
            parent_idx,
            moved_children,
            old_parents,
        })
    }

    /// Removes a single node and frees its side-tables and class refcount.
    /// Returns `(removed, old_parent, class_slot_freed)`.
    pub fn remove_node(&mut self, surface_id: i32, tag: i32) -> (bool, u32, bool) {
        let Some(idx) = self.by_key.remove(&(surface_id, tag)) else {
            return (false, NO_NODE, false);
        };
        let old_parent = self.nodes[idx as usize].parent;
        self.detach_from_parent(old_parent, idx);

        // Detach any remaining children cleanly.
        let kids = std::mem::take(&mut self.nodes[idx as usize].children);
        for c in kids {
            if self.nodes[c as usize].parent == idx {
                self.nodes[c as usize].parent = NO_NODE;
            }
        }
        self.siblings.forget(idx);

        let slot_hint = self.surface_slots[idx as usize] as usize;
        if let Some(list) = self.surfaces.get_mut(&surface_id) {
            let pos = if list.get(slot_hint) == Some(&idx) {
                Some(slot_hint)
            } else {
                list.iter().position(|&n| n == idx)
            };
            if let Some(pos) = pos {
                list.swap_remove(pos);
                if let Some(&moved) = list.get(pos) {
                    self.surface_slots[moved as usize] = pos as u32;
                }
            }
            if list.is_empty() {
                self.surfaces.remove(&surface_id);
            }
        }

        let freed = self.free_slot(idx);
        (true, old_parent, freed)
    }

    /// Removes an entire surface and frees every node, class ref, attribute, inline var, and sibling index.
    /// Returns `(removed_count, any_class_slot_freed)`.
    pub fn remove_surface(&mut self, surface_id: i32) -> (usize, bool) {
        let Some(indices) = self.surfaces.remove(&surface_id) else {
            return (0, false);
        };
        let count = indices.len();
        let mut any_freed = false;
        let mut root_changed = false;

        for &idx in &indices {
            let tag = self.nodes[idx as usize].tag;
            self.by_key.remove(&(surface_id, tag));
            if self.nodes[idx as usize].parent == ROOT_IDX {
                root_changed = true;
            }
            self.siblings.forget(idx);
            any_freed |= self.free_slot(idx);
        }

        if root_changed {
            let mut root_kids = std::mem::take(&mut self.nodes[ROOT_IDX as usize].children);
            root_kids.retain(|&c| {
                let n = &self.nodes[c as usize];
                n.flags.has(NodeFlags::ALIVE) && n.surface_id != surface_id
            });
            for (i, &c) in root_kids.iter().enumerate() {
                self.nodes[c as usize].sibling_index = i as u32;
            }
            self.nodes[ROOT_IDX as usize].children = root_kids;
            self.siblings.forget(ROOT_IDX);
        }

        (count, any_freed)
    }

    fn free_slot(&mut self, idx: u32) -> bool {
        let class_set = self.nodes[idx as usize].class_set;
        let freed = self.classes.release(class_set);
        self.attrs.remove(&idx);
        self.inline_vars.remove(&idx);
        let cur_gen = self.nodes[idx as usize].generation;
        self.nodes[idx as usize] = RnNode {
            generation: cur_gen,
            ..RnNode::default()
        };
        self.surface_slots[idx as usize] = NO_NODE;
        self.free.push(idx);
        freed
    }
}

impl MatchTree for Tree {
    type Key = u32;

    fn component(&self, n: u32) -> ComponentId {
        self.node_component(n)
    }

    fn classes(&self, n: u32) -> &[String] {
        self.node_classes(n)
    }

    fn parent(&self, n: u32) -> Option<u32> {
        if n == ROOT_IDX {
            return None;
        }
        let p = self.nodes[n as usize].parent;
        if p == NO_NODE { None } else { Some(p) }
    }

    fn children(&self, n: u32) -> &[u32] {
        &self.nodes[n as usize].children
    }

    fn states(&self, n: u32) -> u16 {
        let s = self.nodes[n as usize].states;
        if s & State::DISABLED == 0 {
            s | State::ENABLED
        } else {
            s
        }
    }

    fn attributes(&self, n: u32) -> &[(Box<str>, Box<str>)] {
        self.node_attrs(n)
    }

    fn attribute(&self, n: u32, name: &str) -> Option<&str> {
        if let Some((_, v)) = self.node_attrs(n).iter().find(|(k, _)| &**k == name) {
            return Some(v);
        }
        if name == "disabled" && (self.nodes[n as usize].states & State::DISABLED) != 0 {
            return Some("");
        }
        None
    }

    fn is_rtl(&self, n: u32) -> bool {
        self.nodes[n as usize].is_rtl_tree
    }

    fn ancestor_bloom(&self, n: u32) -> [u64; 4] {
        self.nodes[n as usize].ancestor_bloom
    }

    fn kind_id(&self, n: u32) -> Option<u32> {
        if n == ROOT_IDX {
            return None;
        }
        let node = &self.nodes[n as usize];
        Some(node.class_set.saturating_mul(16).saturating_add(node.kind as u32))
    }

    fn position(&self, n: u32) -> Position {
        let node = &self.nodes[n as usize];
        if n == ROOT_IDX || node.flags.has(NodeFlags::IS_SURFACE_ROOT) || node.parent == NO_NODE {
            return Position::ALONE;
        }
        self.siblings.position(self, n)
    }

    fn place(&self, n: u32) -> Place<'_, u32> {
        let node = &self.nodes[n as usize];
        if n == ROOT_IDX || node.flags.has(NodeFlags::IS_SURFACE_ROOT) || node.parent == NO_NODE {
            return Place::ALONE;
        }
        let kids = &self.nodes[node.parent as usize].children;
        let idx = node.sibling_index as usize;
        if kids.get(idx) == Some(&n) {
            Place {
                before: &kids[..idx],
                after: &kids[idx + 1..],
            }
        } else if let Some(pos) = kids.iter().position(|&k| k == n) {
            Place {
                before: &kids[..pos],
                after: &kids[pos + 1..],
            }
        } else {
            Place::ALONE
        }
    }
}

#[inline]
fn or_bloom(a: [u64; 4], b: [u64; 4]) -> [u64; 4] {
    [a[0] | b[0], a[1] | b[1], a[2] | b[2], a[3] | b[3]]
}

fn normalize_attrs(attrs: &[(&str, &str)]) -> Vec<(Box<str>, Box<str>)> {
    if attrs.is_empty() {
        return Vec::new();
    }
    let mut out: Vec<(Box<str>, Box<str>)> = Vec::with_capacity(attrs.len());
    for &(k, v) in attrs {
        if k.is_empty() {
            continue;
        }
        let kl = k.to_ascii_lowercase();
        if let Some(slot) = out.iter_mut().find(|(ek, _)| &**ek == kl.as_str()) {
            slot.1 = v.into();
        } else {
            out.push((kl.into_boxed_str(), v.into()));
        }
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

fn normalize_inline_vars(vars: &[(&str, &str)]) -> Vec<CustomDecl> {
    if vars.is_empty() {
        return Vec::new();
    }
    let mut out: Vec<CustomDecl> = Vec::with_capacity(vars.len());
    for &(k, v) in vars {
        if !k.starts_with("--") {
            continue;
        }
        let Ok(parsed) = parse_components(v) else {
            continue;
        };
        if let Some(slot) = out.iter_mut().find(|d| d.name == k) {
            slot.value = parsed;
        } else {
            out.push(CustomDecl {
                name: k.to_owned(),
                value: parsed,
            });
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

fn extract_dir_attr(attrs: &[(Box<str>, Box<str>)]) -> DirAttr {
    attrs
        .iter()
        .find(|(k, _)| &**k == "dir")
        .map_or(DirAttr::Inherit, |(_, v)| DirAttr::from_attr(v))
}

fn diff_attr_keys(old: &[(Box<str>, Box<str>)], new: &[(Box<str>, Box<str>)]) -> Vec<String> {
    let mut changed = Vec::new();
    let (mut i, mut j) = (0, 0);
    while i < old.len() || j < new.len() {
        match (old.get(i), new.get(j)) {
            (Some((ka, va)), Some((kb, vb))) if ka == kb => {
                if va != vb {
                    changed.push(ka.to_string());
                }
                i += 1;
                j += 1;
            }
            (Some((ka, _)), Some((kb, _))) if ka < kb => {
                changed.push(ka.to_string());
                i += 1;
            }
            (Some((ka, _)), None) => {
                changed.push(ka.to_string());
                i += 1;
            }
            (_, Some((kb, _))) => {
                changed.push(kb.to_string());
                j += 1;
            }
            (None, None) => break,
        }
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn large_container_set_children_and_bulk_remove_maintain_slot_invariants() {
        let mut tree = Tree::new();
        let sid = 1;
        tree.upsert_node(sid, 1, 0, ComponentKind::View as u32, "", &[], &[]);
        for i in 0..1000i32 {
            tree.upsert_node(sid, 10 + i, 1, ComponentKind::View as u32, "card", &[], &[]);
        }
        let tags: Vec<i32> = (0..1000i32).map(|i| 10 + i).collect();
        // Same order -> O(N) no-op.
        assert!(tree.set_children(sid, 1, &tags).is_none());

        // Reverse order + duplicate tag -> deduplicated and sibling indices stay exact.
        let mut rev: Vec<i32> = tags.iter().rev().copied().collect();
        rev.push(10);
        let outcome = tree.set_children(sid, 1, &rev).expect("reorder should change");
        assert!(outcome.moved_children.is_empty());
        let parent_idx = tree.get_idx(sid, 1).unwrap();
        assert_eq!(tree.nodes[parent_idx as usize].children.len(), 1000);
        for (pos, &cidx) in tree.nodes[parent_idx as usize].children.iter().enumerate() {
            assert_eq!(tree.nodes[cidx as usize].sibling_index as usize, pos);
        }

        // Remove half the nodes in reverse order, verifying surface_slots integrity at each step.
        for i in (0..500i32).rev() {
            let (removed, _, _) = tree.remove_node(sid, 10 + i);
            assert!(removed);
        }
        let surf = tree.surfaces.get(&sid).unwrap();
        assert_eq!(surf.len(), 501);
        for (slot, &idx) in surf.iter().enumerate() {
            assert_eq!(tree.surface_slots[idx as usize] as usize, slot);
        }

        // Remove all remaining nodes.
        for i in 500..1000i32 {
            assert!(tree.remove_node(sid, 10 + i).0);
        }
        assert!(tree.remove_node(sid, 1).0);
        assert!(!tree.surfaces.contains_key(&sid));
        assert!(tree.by_key.is_empty());
    }
}
