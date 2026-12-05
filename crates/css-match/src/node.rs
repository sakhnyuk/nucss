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

/// The matches already computed for one [`Sheet`]: by kind of node — its component and sorted
/// classes — for the simple rules, and by the rules a node takes, so that nodes taking the same
/// rules share one [`NodeMatch`]. Use one cache with one sheet only, and drop it with the sheet.
#[derive(Debug, Default)]
pub struct MatchCache {
    kinds: FxHashMap<(ComponentId, Vec<String>), Arc<NodeMatch>>,
    /// [`MatchCache::kinds`] by the host's kind numbers ([`crate::MatchTree::kind_id`]).
    by_kind_id: Vec<Option<Arc<NodeMatch>>>,
    interned: FxHashMap<Vec<u32>, Arc<NodeMatch>>,
    pub stats: MatchStats,
    /// What matching reported (a node over [`MAX_NODE_RULES`]); the caller drains it.
    pub diagnostics: Vec<Diagnostic>,
}

impl MatchCache {
    pub fn new() -> Self {
        Self::default()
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
    /// The simple rules (one compound, no pseudo-class but states) that can apply to a kind of
    /// node, by its component and classes; computed once per kind. `None`: none can.
    pub fn kind_match(
        &self,
        cache: &mut MatchCache,
        component: ComponentId,
        classes: &[String],
    ) -> Option<Arc<NodeMatch>> {
        let mut sorted = classes.to_vec();
        sorted.sort();
        sorted.dedup();
        let key = (component, sorted);
        if let Some(m) = cache.kinds.get(&key) {
            return Some(m.clone()).filter(|m| !m.is_empty());
        }
        cache.stats.kind_matchings += 1;
        let m = Arc::new(self.match_kind(cache, component, &key.1));
        cache.kinds.insert(key, m.clone());
        Some(m).filter(|m| !m.is_empty())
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
        if let Some(Some(m)) = cache.by_kind_id.get(at) {
            return Some(m.clone()).filter(|m| !m.is_empty());
        }
        let m = self.kind_match(cache, component, classes);
        if cache.by_kind_id.len() <= at {
            cache.by_kind_id.resize(at + 1, None);
        }
        // What `kind_match` keeps, empty matches included.
        let mut sorted = classes.to_vec();
        sorted.sort();
        sorted.dedup();
        cache.by_kind_id[at] = cache.kinds.get(&(component, sorted)).cloned();
        m
    }

    /// The rules of one kind of node: each list of the index once, each rule at most once.
    fn match_kind(
        &self,
        cache: &mut MatchCache,
        component: ComponentId,
        classes: &[String],
    ) -> NodeMatch {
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
        self.node_match_of(rules, &mut cache.diagnostics)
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
        rules.sort_by_key(|&i| self.cascade_key(i));
        rules.dedup();
        if let Some(found) = cache.interned.get(&rules) {
            return NodeMatchOutcome {
                matched: Some(found.clone()),
                later,
            };
        }
        let made = Arc::new(self.node_match_of(rules.clone(), &mut cache.diagnostics));
        cache.interned.insert(rules, made.clone());
        NodeMatchOutcome {
            matched: Some(made),
            later,
        }
    }

    /// The rules of a match that apply now, in cascade order: those whose subject's states are
    /// within `states`, whose `:root` holds (`root`: the node has no parent), and whose
    /// `@media` and `@container` conditions hold in `bits` (indexed as [`NodeMatch::conds`];
    /// see [`Sheet::node_bits`]). A bit past the end of `bits` is false.
    pub fn applying(&self, m: &NodeMatch, bits: &[bool], states: u16, root: bool) -> Vec<u32> {
        let media = self.stylesheet().media.len();
        let bit = |i: usize| bits.get(i).copied().unwrap_or(false);
        m.rules
            .iter()
            .copied()
            .filter(|&i| {
                let Some(r) = self.stylesheet().rules.get(i as usize) else {
                    return false;
                };
                let s = &r.selector.subject;
                !(s.root && !root)
                    && s.states & !states == 0
                    && r.media.is_none_or(|q| bit(usize::from(q)))
                    && r.container.is_none_or(|c| bit(media + usize::from(c)))
            })
            .collect()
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
        let mut m = Matcher::new(tree);
        match self.node_match(cache, &mut m, n, true).matched {
            Some(nm) => self.applying(&nm, bits, tree.states(n), tree.parent(n).is_none()),
            None => Vec::new(),
        }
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
        mut holds: impl FnMut(u16) -> bool,
    ) -> (Vec<u32>, bool) {
        let mut m = Matcher::new(tree);
        let Some(nm) = self.node_match(cache, &mut m, n, true).matched else {
            return (Vec::new(), false);
        };
        let media = self.stylesheet().media.len();
        let containers: Vec<u16> = nm
            .conds
            .iter()
            .filter_map(|&c| usize::from(c).checked_sub(media))
            .filter_map(|c| u16::try_from(c).ok())
            .collect();
        let held: Vec<u16> = containers.iter().copied().filter(|&c| holds(c)).collect();
        let bits = self.node_bits(bits, &held);
        let applying = self.applying(&nm, &bits, tree.states(n), tree.parent(n).is_none());
        (applying, !containers.is_empty())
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

    /// The match of a set of rules, in cascade order: the conditions and states they read.
    fn node_match_of(&self, mut rules: Vec<u32>, diag: &mut Vec<Diagnostic>) -> NodeMatch {
        rules.sort_by_key(|&i| self.cascade_key(i));
        rules.dedup();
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
