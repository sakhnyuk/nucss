//! A node's match: the rules that can apply to it, in cascade order, with what decides which of
//! them apply now ([`NodeMatch`]); and the rules that apply ([`Sheet::applying`]).

use std::borrow::Cow;
use crate::hash::{FxHashMap, FxHashSet};
use std::sync::Arc;

use css_schema::{ComponentId, Pseudo, Selector, Style};

use crate::sheet::{DiagKind, Diagnostic, MAX_NODE_RULES, Sheet};
use crate::{MatchTree, Matcher};

/// The rules that can apply to a node, and what decides which of them apply now. A rule is in
/// it when its selector matches the node with the subject compound's own state bits set aside
/// ([`Matcher::fits`]); whether it applies then depends only on the node's own states, whether
/// it is the root, and the condition bits ([`Sheet::applying`]). Nodes that can take the same
/// rules share one `NodeMatch` (through a [`MatchCache`]), so a cascade can cache its result by
/// `(Arc::as_ptr(match), condition bits of conds, states & match.states, root)`.
#[derive(Debug, Default, PartialEq)]
pub struct NodeMatch {
    /// Stable identifier within the [`MatchCache`] that created this match (`0` when empty).
    pub id: u32,
    /// Rule indices in cascade order ([`Sheet::cascade_key`]), each once.
    pub rules: Vec<u32>,
    /// The conditions those rules read: `@media` ones by their index into the stylesheet's
    /// `media`, `@container` ones after them (`media.len() + index`). Ascending.
    pub conds: Vec<u16>,
    /// The state bits the rules' subjects name themselves: a change of the node's other bits
    /// leaves which of these rules apply as it was (but see [`crate::StateReads`]).
    pub states: u16,
    /// Whether one of the rules' subjects is `:root`.
    pub root: bool,
    /// Whether one of those rules has `!important` declarations.
    pub important: bool,
    /// Whether one of those rules — under any condition or state — declares a radius or a
    /// background longhand: they then follow the node's frame.
    pub framed: bool,
    /// Whether one of those rules declares a custom property.
    pub custom: bool,
    /// Whether one of those rules has a declaration that reads one (`Style::Pending`).
    pub pending: bool,
    /// Whether one of those rules styles a part (`::placeholder`…).
    pub parts: bool,
}

impl NodeMatch {
    pub fn is_empty(&self) -> bool {
        self.rules.is_empty()
    }
}

/// What [`Sheet::node_match`] found.
#[derive(Debug, Default)]
pub struct NodeMatchOutcome {
    /// `None`: no rule can apply to the node.
    pub matched: Option<Arc<NodeMatch>>,
    /// With `late` false: whether a rule left out could match — the node is to be matched
    /// again once its children and later siblings are there.
    pub later: bool,
}

/// Counters of the work done, for tests and measurements.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MatchStats {
    /// Kinds of node (component and classes) matched against the simple rules: cache misses.
    pub kind_matchings: u64,
    /// Nodes matched against the complex rules.
    pub node_matchings: u64,
    /// Simple rules looked at while matching kinds.
    pub rule_visits: u64,
}

/// Summary of a node kind's simple-rule match, returned in O(1) from [`MatchCache`].
#[derive(Clone, Copy, Debug)]
pub struct KindSimpleSummary {
    pub states: u16,
    pub has_container: bool,
    pub is_empty: bool,
    pub framed: bool,
    pub pending: bool,
}

/// The matches already computed for one [`Sheet`]: by kind of node — its component and sorted
/// classes — for the simple rules, and by the rules a node takes, so that nodes taking the same
/// rules share one [`NodeMatch`]. Use one cache with one sheet only, and drop it with the sheet.
#[derive(Debug, Default)]
pub struct MatchCache {
    kinds: FxHashMap<ComponentId, FxHashMap<Vec<String>, Option<Arc<NodeMatch>>>>,
    /// [`MatchCache::kinds`] by the host's kind numbers ([`crate::MatchTree::kind_id`]):
    /// `None` when not cached yet, `Some(None)` when cached with no simple rules.
    by_kind_id: Vec<Option<Option<Arc<NodeMatch>>>>,
    /// Per-`kind_id` deduplicated `(rule_idx, ancestors_bloom)` candidates from `ComplexIndex`
    /// (`by_class ∪ by_component ∪ other`, excluding `by_attribute`).
    complex_by_kind: Vec<Option<Box<[(u32, [u64; 4])]>>>,
    interned: FxHashMap<Vec<u32>, Arc<NodeMatch>>,
    /// Next non-zero identifier for a newly interned non-empty [`NodeMatch`].
    next_id: u32,
    /// Per-`id` flags (`bit 0 = framed`, `bit 1 = pending`) for O(1) lookup from `NodeMatch::id`.
    meta_by_id: Vec<u8>,
    pub stats: MatchStats,
    /// What matching reported (a node over [`MAX_NODE_RULES`]); the caller drains it.
    pub diagnostics: Vec<Diagnostic>,
}

impl MatchCache {
    pub fn new() -> Self {
        Self::default()
    }

    fn next_id(&mut self) -> u32 {
        self.next_id = self
            .next_id
            .checked_add(1)
            .expect("NodeMatch id overflow");
        self.next_id
    }

    fn record_meta(&mut self, nm: &NodeMatch) {
        let id = nm.id as usize;
        if self.meta_by_id.len() <= id {
            self.meta_by_id.resize(id + 1, 0);
        }
        self.meta_by_id[id] = u8::from(nm.framed) | (u8::from(nm.pending) << 1);
    }

    /// Whether the cached [`NodeMatch`] with `id` declares any `follows_frame` or `Pending` rule.
    /// `id == 0` (no matched rules) always returns `false`.
    #[inline]
    pub fn may_need_box(&self, id: u32) -> bool {
        self.meta_by_id.get(id as usize).copied().unwrap_or(0) != 0
    }
}

/// Whether a simple selector fits a kind of node (`:root` and states are decided per node).
fn selector_fits(sel: &Selector, component: ComponentId, classes: &[String]) -> bool {
    sel.is_simple()
        && sel.subject.component.is_none_or(|c| c == component)
        && sel
            .subject
            .classes
            .iter()
            .all(|c| classes.iter().any(|n| n == c))
}

impl Sheet {
    /// Looks up or computes the simple-rule match for `(component, classes)` where `classes` is
    /// already sorted and deduplicated.
    fn kind_match_sorted(
        &self,
        cache: &mut MatchCache,
        component: ComponentId,
        classes: Cow<'_, [String]>,
    ) -> Option<Arc<NodeMatch>> {
        if let Some(found) = cache
            .kinds
            .get(&component)
            .and_then(|m| m.get(classes.as_ref()))
        {
            return found.clone();
        }
        cache.stats.kind_matchings += 1;
        let m = self.match_kind(cache, component, classes.as_ref());
        cache
            .kinds
            .entry(component)
            .or_default()
            .insert(classes.into_owned(), m.clone());
        m
    }

    /// The simple rules (one compound, no pseudo-class but states) that can apply to a kind of
    /// node, by its component and classes; computed once per kind. `None`: none can.
    pub fn kind_match(
        &self,
        cache: &mut MatchCache,
        component: ComponentId,
        classes: &[String],
    ) -> Option<Arc<NodeMatch>> {
        let sorted = if classes.windows(2).all(|w| w[0] < w[1]) {
            Cow::Borrowed(classes)
        } else {
            let mut v = classes.to_vec();
            v.sort();
            v.dedup();
            Cow::Owned(v)
        };
        self.kind_match_sorted(cache, component, sorted)
    }

    /// [`Sheet::kind_match`] by the host's number for the kind ([`crate::MatchTree::kind_id`]):
    /// no copy of the classes, no hashing of them.
    pub fn kind_match_by_id(
        &self,
        cache: &mut MatchCache,
        id: u32,
        component: ComponentId,
        classes: &[String],
    ) -> Option<Arc<NodeMatch>> {
        let at = id as usize;
        if let Some(Some(entry)) = cache.by_kind_id.get(at) {
            return entry.clone();
        }
        let m = self.kind_match(cache, component, classes);
        if cache.by_kind_id.len() <= at {
            cache.by_kind_id.resize(at + 1, None);
        }
        cache.by_kind_id[at] = Some(m.clone());
        m
    }

    /// The rules of one kind of node: each list of the index once, each rule at most once.
    fn match_kind(
        &self,
        cache: &mut MatchCache,
        component: ComponentId,
        classes: &[String],
    ) -> Option<Arc<NodeMatch>> {
        let mut seen = FxHashSet::default();
        let mut rules: Vec<u32> = Vec::new();
        let rules_of = &self.stylesheet().rules;
        let mut consider = |list: Option<&Vec<u32>>, visits: &mut u64| {
            for &i in list.into_iter().flatten() {
                *visits += 1;
                let r = &rules_of[i as usize];
                if selector_fits(&r.selector, component, classes) && seen.insert(i) {
                    rules.push(i);
                }
            }
        };
        let mut visits = 0;
        for c in classes {
            consider(self.by_class.get(c), &mut visits);
        }
        consider(self.by_component.get(&component), &mut visits);
        consider(Some(&self.other), &mut visits);
        cache.stats.rule_visits += visits;
        if rules.is_empty() {
            return None;
        }
        Some(self.intern_match(cache, rules))
    }

    /// Interns a non-empty rule set in `cache` (sorted in cascade order, deduplicated), returning
    /// a shared [`NodeMatch`] with a stable non-zero `id` within `cache`.
    fn intern_match(&self, cache: &mut MatchCache, mut rules: Vec<u32>) -> Arc<NodeMatch> {
        debug_assert!(!rules.is_empty());
        rules.sort_by_key(|&i| self.cascade_key(i));
        rules.dedup();
        if let Some(found) = cache.interned.get(&rules) {
            return found.clone();
        }
        let id = cache.next_id();
        let made = Arc::new(self.node_match_of(id, rules.clone(), &mut cache.diagnostics));
        cache.record_meta(&made);
        cache.interned.insert(rules, made.clone());
        made
    }

    fn kind_match_sorted_ref<'c>(
        &self,
        cache: &'c mut MatchCache,
        component: ComponentId,
        classes: Cow<'_, [String]>,
    ) -> Option<&'c NodeMatch> {
        let hit = cache
            .kinds
            .get(&component)
            .and_then(|m| m.get(classes.as_ref()))
            .is_some();
        if !hit {
            cache.stats.kind_matchings += 1;
            let m = self.match_kind(cache, component, classes.as_ref());
            cache
                .kinds
                .entry(component)
                .or_default()
                .insert(classes.as_ref().to_vec(), m);
        }
        cache
            .kinds
            .get(&component)
            .and_then(|m| m.get(classes.as_ref()))
            .and_then(|opt| opt.as_deref())
    }

    fn kind_match_ref<'c>(
        &self,
        cache: &'c mut MatchCache,
        component: ComponentId,
        classes: &[String],
    ) -> Option<&'c NodeMatch> {
        let sorted = if classes.windows(2).all(|w| w[0] < w[1]) {
            Cow::Borrowed(classes)
        } else {
            let mut v = classes.to_vec();
            v.sort();
            v.dedup();
            Cow::Owned(v)
        };
        self.kind_match_sorted_ref(cache, component, sorted)
    }

    fn kind_match_by_id_ref<'c>(
        &self,
        cache: &'c mut MatchCache,
        id: u32,
        component: ComponentId,
        classes: &[String],
    ) -> Option<&'c NodeMatch> {
        let at = id as usize;
        if !matches!(cache.by_kind_id.get(at), Some(Some(_))) {
            let m = self.kind_match(cache, component, classes);
            if cache.by_kind_id.len() <= at {
                cache.by_kind_id.resize(at + 1, None);
            }
            cache.by_kind_id[at] = Some(m);
        }
        cache.by_kind_id[at].as_ref().and_then(|opt| opt.as_deref())
    }

    fn intern_match_ref<'c>(
        &self,
        cache: &'c mut MatchCache,
        mut rules: Vec<u32>,
    ) -> &'c NodeMatch {
        debug_assert!(!rules.is_empty());
        rules.sort_by_key(|&i| self.cascade_key(i));
        rules.dedup();
        let MatchCache {
            interned,
            next_id,
            meta_by_id,
            diagnostics,
            ..
        } = cache;
        &**interned.entry(rules).or_insert_with_key(|rules| {
            *next_id = next_id.checked_add(1).expect("NodeMatch id overflow");
            let nm = self.node_match_of(*next_id, rules.clone(), diagnostics);
            let at = nm.id as usize;
            if meta_by_id.len() <= at {
                meta_by_id.resize(at + 1, 0);
            }
            meta_by_id[at] = u8::from(nm.framed) | (u8::from(nm.pending) << 1);
            Arc::new(nm)
        })
    }

    /// Per-`kind_id` deduplicated complex rule candidates `(rule_idx, ancestors_bloom)` from
    /// `by_class ∪ by_component ∪ other` (excluding `by_attribute`).
    pub fn kind_complex_candidates<'c>(
        &self,
        cache: &'c mut MatchCache,
        kind_id: u32,
        component: ComponentId,
        classes: &[String],
    ) -> &'c [(u32, [u64; 4])] {
        let at = kind_id as usize;
        if cache.complex_by_kind.get(at).and_then(|e| e.as_ref()).is_none() {
            let complex = self.complex();
            let mut list: Vec<(u32, [u64; 4])> = Vec::new();
            let mut push_bucket = |bucket: &[u32]| {
                for &i in bucket {
                    if !list.iter().any(|(existing, _)| *existing == i) {
                        list.push((i, complex.ancestors[i as usize]));
                    }
                }
            };
            for c in classes {
                if let Some(b) = complex.by_class.get(c) {
                    push_bucket(b);
                }
            }
            if let Some(b) = complex.by_component.get(&component) {
                push_bucket(b);
            }
            push_bucket(&complex.other);
            if cache.complex_by_kind.len() <= at {
                cache.complex_by_kind.resize(at + 1, None);
            }
            cache.complex_by_kind[at] = Some(list.into_boxed_slice());
        }
        cache.complex_by_kind[at].as_deref().unwrap_or(&[])
    }

    /// O(1) summary of a node kind's simple-rule match (zero `Arc::clone`).
    pub fn kind_simple_summary(
        &self,
        cache: &mut MatchCache,
        kind_id: u32,
        component: ComponentId,
        classes: &[String],
    ) -> KindSimpleSummary {
        let Some(nm) = self.kind_match_by_id_ref(cache, kind_id, component, classes) else {
            return KindSimpleSummary {
                states: 0,
                has_container: false,
                is_empty: true,
                framed: false,
                pending: false,
            };
        };
        let media = self.stylesheet().media.len();
        let has_container = nm.conds.last().is_some_and(|&c| usize::from(c) >= media);
        KindSimpleSummary {
            states: nm.states,
            has_container,
            is_empty: false,
            framed: nm.framed,
            pending: nm.pending,
        }
    }

    /// Borrows the node's [`NodeMatch`] from `cache` without `Arc::clone` / `Arc::drop`.
    fn node_match_ref<'c, T: MatchTree>(
        &self,
        cache: &'c mut MatchCache,
        m: &mut Matcher<'_, T>,
        n: T::Key,
        late: bool,
    ) -> (Option<&'c NodeMatch>, bool) {
        let t = m.tree;
        let kind_id = t.kind_id(n);
        let (complex, later) = if self.complex().is_empty() {
            (Vec::new(), false)
        } else if let Some(id) = kind_id
            && (self.complex().by_attribute.is_empty() || t.attributes(n).is_empty())
        {
            let candidates = self.kind_complex_candidates(cache, id, t.component(n), t.classes(n));
            self.complex()
                .matching_candidates(self.stylesheet(), m, n, late, candidates)
        } else {
            self.complex().matching(self.stylesheet(), m, n, late)
        };
        cache.stats.node_matchings += 1;
        if complex.is_empty() {
            let base = match kind_id {
                Some(id) => self.kind_match_by_id_ref(cache, id, t.component(n), t.classes(n)),
                None => self.kind_match_ref(cache, t.component(n), t.classes(n)),
            };
            return (base, later);
        }
        let mut rules = match kind_id {
            Some(id) => self
                .kind_match_by_id_ref(cache, id, t.component(n), t.classes(n))
                .map(|b| b.rules.clone())
                .unwrap_or_default(),
            None => self
                .kind_match_ref(cache, t.component(n), t.classes(n))
                .map(|b| b.rules.clone())
                .unwrap_or_default(),
        };
        rules.extend(complex);
        (Some(self.intern_match_ref(cache, rules)), later)
    }

    /// The match of node `n`: the simple rules of its kind and the complex rules that fit it.
    /// `late` false leaves out the rules that read the node's children or later siblings (see
    /// [`crate::ComplexIndex::matching`]); a tree that is complete passes true.
    pub fn node_match<T: MatchTree>(
        &self,
        cache: &mut MatchCache,
        m: &mut Matcher<'_, T>,
        n: T::Key,
        late: bool,
    ) -> NodeMatchOutcome {
        let t = m.tree;
        let base = match t.kind_id(n) {
            Some(id) => self.kind_match_by_id(cache, id, t.component(n), t.classes(n)),
            None => self.kind_match(cache, t.component(n), t.classes(n)),
        };
        let (complex, later) = if self.complex().is_empty() {
            (Vec::new(), false)
        } else {
            self.complex().matching(self.stylesheet(), m, n, late)
        };
        cache.stats.node_matchings += 1;
        if complex.is_empty() {
            return NodeMatchOutcome {
                matched: base,
                later,
            };
        }
        let mut rules = base.map(|b| b.rules.clone()).unwrap_or_default();
        rules.extend(complex);
        let made = self.intern_match(cache, rules);
        NodeMatchOutcome {
            matched: Some(made),
            later,
        }
    }

    /// Writes the rules of a match that apply now into `out`, in cascade order, clearing `out`
    /// first. Returns whether every rule in `m` applied (`out.len() == m.rules.len()`).
    pub fn applying_into(
        &self,
        m: &NodeMatch,
        bits: &[bool],
        states: u16,
        root: bool,
        out: &mut Vec<u32>,
    ) -> bool {
        out.clear();
        if m.states == 0 && !m.root && m.conds.is_empty() {
            out.extend_from_slice(&m.rules);
            return true;
        }
        let all = &self.stylesheet().rules;
        let media = self.stylesheet().media.len();
        let bit = |i: usize| bits.get(i).copied().unwrap_or(false);
        for &i in &m.rules {
            let Some(r) = all.get(i as usize) else {
                continue;
            };
            let s = &r.selector.subject;
            if !(s.root && !root)
                && s.states & !states == 0
                && r.media.is_none_or(|q| bit(usize::from(q)))
                && r.container.is_none_or(|c| bit(media + usize::from(c)))
            {
                out.push(i);
            }
        }
        out.len() == m.rules.len()
    }

    /// The rules of a match that apply now, in cascade order: those whose subject's states are
    /// within `states`, whose `:root` holds (`root`: the node has no parent), and whose
    /// `@media` and `@container` conditions hold in `bits` (indexed as [`NodeMatch::conds`];
    /// see [`Sheet::node_bits`]). A bit past the end of `bits` is false.
    pub fn applying(&self, m: &NodeMatch, bits: &[bool], states: u16, root: bool) -> Vec<u32> {
        let mut out = Vec::new();
        self.applying_into(m, bits, states, root, &mut out);
        out
    }

    /// Like [`Sheet::match_node`], writing the applying rules into `out` (cleared first).
    /// Returns `Some(id)` when `out` equals a whole cached [`NodeMatch`] (`0` when `out` is
    /// empty), or `None` when only a proper non-empty subset of the node's [`NodeMatch`] applied.
    pub fn match_node_into<T: MatchTree>(
        &self,
        cache: &mut MatchCache,
        tree: &T,
        n: T::Key,
        bits: &[bool],
        out: &mut Vec<u32>,
    ) -> Option<u32> {
        out.clear();
        let mut m = Matcher::new(tree);
        let Some(nm) = self.node_match_ref(cache, &mut m, n, true).0 else {
            return Some(0);
        };
        let whole = self.applying_into(nm, bits, tree.states(n), tree.parent(n).is_none(), out);
        if out.is_empty() {
            Some(0)
        } else if whole {
            Some(nm.id)
        } else {
            None
        }
    }

    /// The rules that apply to node `n` of a complete tree now, in cascade order: its match
    /// ([`Sheet::node_match`] with `late`), then [`Sheet::applying`] with the node's own states
    /// from the tree.
    pub fn match_node<T: MatchTree>(
        &self,
        cache: &mut MatchCache,
        tree: &T,
        n: T::Key,
        bits: &[bool],
    ) -> Vec<u32> {
        let mut out = Vec::new();
        self.match_node_into(cache, tree, n, bits, &mut out);
        out
    }

    /// Like [`Sheet::match_node_in`], writing the applying rules into `out` (cleared first).
    /// Returns `(whole_id, reads_containers)` where `whole_id` is as in [`Sheet::match_node_into`].
    pub fn match_node_in_into<T: MatchTree>(
        &self,
        cache: &mut MatchCache,
        tree: &T,
        n: T::Key,
        bits: &[bool],
        mut holds: impl FnMut(u16) -> bool,
        out: &mut Vec<u32>,
    ) -> (Option<u32>, bool) {
        out.clear();
        let mut m = Matcher::new(tree);
        let Some(nm) = self.node_match_ref(cache, &mut m, n, true).0 else {
            return (Some(0), false);
        };
        let media = self.stylesheet().media.len();
        let mut reads_containers = false;
        let mut held: Vec<u16> = Vec::new();
        for &c in &nm.conds {
            if let Some(c) = usize::from(c)
                .checked_sub(media)
                .and_then(|c| u16::try_from(c).ok())
            {
                reads_containers = true;
                if holds(c) {
                    held.push(c);
                }
            }
        }
        let bits = self.node_bits(bits, &held);
        let whole = self.applying_into(nm, &bits, tree.states(n), tree.parent(n).is_none(), out);
        let id = if out.is_empty() {
            Some(0)
        } else if whole {
            Some(nm.id)
        } else {
            None
        };
        (id, reads_containers)
    }

    /// [`Sheet::match_node`] with the node's `@container` conditions evaluated: `holds(c)` says
    /// whether container condition `c` (an index into the stylesheet's `containers`) holds for
    /// the node; it is asked only for the conditions the node's matched rules have. Also whether
    /// any of them has one: the node's style then depends on its containers.
    pub fn match_node_in<T: MatchTree>(
        &self,
        cache: &mut MatchCache,
        tree: &T,
        n: T::Key,
        bits: &[bool],
        holds: impl FnMut(u16) -> bool,
    ) -> (Vec<u32>, bool) {
        let mut out = Vec::new();
        let (_, reads_containers) = self.match_node_in_into(cache, tree, n, bits, holds, &mut out);
        (out, reads_containers)
    }

    /// The condition bits of one node: the `@media` bits of the environment
    /// ([`Sheet::condition_bits`]), then its own `@container` conditions that hold (`cbits`, by
    /// index into the stylesheet's `containers`).
    pub fn node_bits<'b>(&self, bits: &'b [bool], cbits: &[u16]) -> Cow<'b, [bool]> {
        if cbits.is_empty() {
            return Cow::Borrowed(bits);
        }
        let media = self.stylesheet().media.len();
        let mut v = bits.to_vec();
        v.resize(media + self.stylesheet().containers.len(), false);
        for c in cbits {
            if let Some(b) = v.get_mut(media + usize::from(*c)) {
                *b = true;
            }
        }
        Cow::Owned(v)
    }

    /// The match of a set of rules (already sorted in cascade order and deduplicated): the
    /// conditions and states they read.
    fn node_match_of(&self, id: u32, mut rules: Vec<u32>, diag: &mut Vec<Diagnostic>) -> NodeMatch {
        if rules.len() > MAX_NODE_RULES {
            diag.push(Diagnostic::new(
                DiagKind::StylesheetInvalid,
                format!(
                    "a node matches {} rules, more than {MAX_NODE_RULES}: it keeps the last ones in cascade order",
                    rules.len()
                ),
            ));
            rules.drain(..rules.len() - MAX_NODE_RULES);
        }
        let all = &self.stylesheet().rules;
        let media_len = self.stylesheet().media.len();
        let mut conds: Vec<u16> = rules
            .iter()
            .flat_map(|&i| {
                let r = &all[i as usize];
                r.media.into_iter().chain(
                    r.container
                        .map(|c| u16::try_from(media_len + usize::from(c)).unwrap_or(u16::MAX)),
                )
            })
            .collect();
        conds.sort_unstable();
        conds.dedup();
        let any = |f: &dyn Fn(&css_schema::StyleRule) -> bool| {
            rules.iter().any(|&i| f(&all[i as usize]))
        };
        let states = rules
            .iter()
            .fold(0, |s, &i| s | all[i as usize].selector.subject.states);
        NodeMatch {
            id,
            conds,
            states,
            root: any(&|r| r.selector.subject.root),
            important: any(&|r| r.important),
            framed: any(&|r| {
                r.decls
                    .iter()
                    .filter_map(|d| d.known())
                    .any(|d| d.prop().follows_frame())
            }),
            custom: any(&|r| !r.custom.is_empty()),
            pending: any(&|r| {
                r.decls
                    .iter()
                    .any(|d| matches!(d.known(), Some(Style::Pending { .. })))
            }),
            parts: any(&|r| {
                r.selector
                    .subject
                    .pseudo
                    .iter()
                    .any(|p| matches!(p.known(), Some(Pseudo::Part(_))))
            }),
            rules,
        }
    }
}
