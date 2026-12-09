//! Right-to-left matching of selectors against a node of a [`MatchTree`]; the states come from
//! [`MatchTree::states`] and match on every compound.

use css_schema::catalog::component::SPAN;
use css_schema::{
    AttrCase, AttrOp, AttrSelector, Combinator, Compound, Nth, Pseudo, Relative, Selector, StyleSheet,
};

use crate::sheet::{attribute_key, bloom_add, class_key, component_key};
use crate::tree::MatchTree;

/// The bloom bits of a node's ancestors' classes and components.
pub(crate) fn bloom_of<T: MatchTree + ?Sized>(t: &T, n: T::Key) -> [u64; 4] {
    let mut out = [0u64; 4];
    let mut a = t.parent(n);
    while let Some(p) = a {
        bloom_add(&mut out, component_key(t.component(p)));
        for c in t.classes(p) {
            bloom_add(&mut out, class_key(c));
        }
        for (k, _) in t.attributes(p) {
            bloom_add(&mut out, attribute_key(k));
        }
        a = t.parent(p);
    }
    out
}

/// Matching of selectors against the nodes of a tree.
pub struct Matcher<'a, T: MatchTree> {
    pub tree: &'a T,
    /// Compound checks made, for tests.
    pub visits: u64,
}

impl<'a, T: MatchTree> Matcher<'a, T> {
    pub fn new(tree: &'a T) -> Self {
        Matcher { tree, visits: 0 }
    }

    /// Which of the stylesheet's reader compounds (see [`crate::ComplexIndex::readers`]) the
    /// node matches, as a bit set.
    pub fn reader_bits(
        &mut self,
        sheet: &StyleSheet,
        readers: &[(u32, u16)],
        n: T::Key,
    ) -> Box<[u64]> {
        let mut bits = Vec::new();
        self.reader_bits_into(sheet, readers, n, &mut bits);
        bits.into()
    }

    /// [`Matcher::reader_bits`] into `bits` (cleared first), so that a caller comparing them with the node's
    /// last ones allocates nothing.
    pub fn reader_bits_into(&mut self, sheet: &StyleSheet, readers: &[(u32, u16)], n: T::Key, bits: &mut Vec<u64>) {
        bits.clear();
        bits.resize(readers.len().div_ceil(64), 0);
        for (i, (rule, k)) in readers.iter().enumerate() {
            let c = sheet
                .rules
                .get(*rule as usize)
                .and_then(|r| r.selector.rest.get(usize::from(*k)))
                .map(|(_, c)| c);
            if c.is_some_and(|c| self.compound(c, n, false, 0)) {
                bits[i / 64] |= 1 << (i % 64);
            }
        }
    }

    /// Whether the selector matches the node, except for the state bits of the subject compound
    /// itself (`Compound::states` of `sel.subject`): those are left to
    /// [`crate::Sheet::applying`], so that a node's match survives a change of its own states
    /// ([`crate::NodeMatch::states`]). Every other state — in another compound, inside
    /// `:not()`, `:is()`, `:where()`, `:has()`, `:nth-child(of S)`, also of the subject — is
    /// read here from [`MatchTree::states`].
    pub fn fits(&mut self, sel: &Selector, n: T::Key) -> bool {
        self.chain(sel, 0, n, true, 0)
    }

    /// Whether the selector matches the node, its subject's states included.
    pub fn fits_now(&mut self, sel: &Selector, n: T::Key) -> bool {
        self.chain(sel, 0, n, false, 0)
    }

    /// Whether compounds `k..` of the selector match from node `n` leftwards.
    fn chain(&mut self, sel: &Selector, k: usize, n: T::Key, subject: bool, depth: u32) -> bool {
        let c = if k == 0 {
            &sel.subject
        } else {
            &sel.rest[k - 1].1
        };
        let deferred = subject && k == 0;
        if !self.compound_cheap(c, n, deferred) {
            return false;
        }
        // When `c` has pseudo-classes (e.g. `:last-of-type`, `:nth-child`) and is joined to its
        // parent by `>`, reject non-matching parents with cheap checks before computing sibling
        // indices or evaluating nested lists on `n`.
        if !c.pseudo.is_empty()
            && let Some((Combinator::Child, parent_c)) = sel.rest.get(k)
        {
            let Some(p) = self.tree.parent(n) else {
                return false;
            };
            if !self.compound_cheap(parent_c, p, false) {
                return false;
            }
            if !self.compound_pseudo(c, n, depth) {
                return false;
            }
            if !self.compound_pseudo(parent_c, p, depth) {
                return false;
            }
            return self.chain_after(sel, k + 1, p, depth);
        }
        if !self.compound_pseudo(c, n, depth) {
            return false;
        }
        self.chain_after(sel, k, n, depth)
    }

    fn chain_after(&mut self, sel: &Selector, k: usize, n: T::Key, depth: u32) -> bool {
        let Some((comb, _)) = sel.rest.get(k) else {
            return true;
        };
        let t = self.tree;
        match comb {
            Combinator::Child => t
                .parent(n)
                .is_some_and(|p| self.chain(sel, k + 1, p, false, depth)),
            Combinator::Descendant => {
                let mut a = t.parent(n);
                while let Some(p) = a {
                    if self.chain(sel, k + 1, p, false, depth) {
                        return true;
                    }
                    a = t.parent(p);
                }
                false
            }
            Combinator::Next => t
                .place(n)
                .before
                .iter()
                .rev()
                .find(|k| !t.is_text(**k))
                .is_some_and(|prev| self.chain(sel, k + 1, *prev, false, depth)),
            Combinator::Later => t
                .place(n)
                .before
                .iter()
                .rev()
                .any(|prev| self.chain(sel, k + 1, *prev, false, depth)),
        }
    }

    /// Whether node `n` is the compound. `deferred`: the compound is the subject of the rule,
    /// whose own state bits are left to the caller.
    fn compound(&mut self, c: &Compound, n: T::Key, deferred: bool, depth: u32) -> bool {
        self.compound_cheap(c, n, deferred) && self.compound_pseudo(c, n, depth)
    }

    /// O(1) checks of a compound (component, `:root`, classes, text exclusion, states).
    fn compound_cheap(&mut self, c: &Compound, n: T::Key, deferred: bool) -> bool {
        self.visits += 1;
        let t = self.tree;
        if c.component.is_some_and(|k| k != t.component(n)) {
            return false;
        }
        if c.root && t.parent(n).is_some() {
            return false;
        }
        let classes = t.classes(n);
        if !c.classes.iter().all(|x| classes.iter().any(|y| y == x)) {
            return false;
        }
        // A string between spans is no element. It has no classes: only a compound without
        // one, and of no other component, could take it.
        if c.classes.is_empty() && c.component.is_none_or(|k| k == SPAN) && t.is_text(n) {
            return false;
        }
        // The host supplies every state with the tree, so any compound reads them.
        if !deferred && c.states & !t.states(n) != 0 {
            return false;
        }
        true
    }

    /// Pseudo-class checks of a compound.
    fn compound_pseudo(&mut self, c: &Compound, n: T::Key, depth: u32) -> bool {
        c.pseudo.iter().all(|p| match p.known() {
            Some(p) => self.pseudo(p, n, depth),
            None => false,
        })
    }

    fn list(&mut self, list: &[Selector], n: T::Key, depth: u32) -> bool {
        depth < Selector::MAX_NESTING && list.iter().any(|s| self.chain(s, 0, n, false, depth + 1))
    }

    fn pseudo(&mut self, p: &Pseudo, n: T::Key, depth: u32) -> bool {
        let t = self.tree;
        let holds = |nth: &Nth, i: usize| nth.holds(i64::try_from(i).unwrap_or(i64::MAX));
        match p {
            Pseudo::Part(_) => true,
            Pseudo::Attr(a) => self.attribute(a, n),
            Pseudo::Empty => t.children(n).is_empty() && !t.has_text(n),
            Pseudo::Not(list) => !self.list(list, n, depth),
            Pseudo::Is(list) | Pseudo::Where(list) => self.list(list, n, depth),
            Pseudo::Has(list) => {
                depth < Selector::MAX_NESTING && list.iter().any(|r| self.has(r, n, depth + 1))
            }
            Pseudo::NthChild(nth) | Pseudo::NthLastChild(nth) => match &nth.of {
                // `of S`: the siblings on one side that match `S`, each matched — CSS's own
                // cost for `of S`.
                Some(of) => {
                    if !self.list(of, n, depth) {
                        return false;
                    }
                    let pl = t.place(n);
                    let side = if matches!(p, Pseudo::NthLastChild(_)) {
                        pl.after
                    } else {
                        pl.before
                    };
                    t.steps(side.len());
                    holds(
                        nth,
                        1 + side.iter().filter(|k| self.list(of, **k, depth)).count(),
                    )
                }
                None => {
                    let at = t.position(n);
                    if matches!(p, Pseudo::NthLastChild(_)) {
                        holds(nth, at.count + 1 - at.index)
                    } else {
                        holds(nth, at.index)
                    }
                }
            },
            Pseudo::FirstChild => t.position(n).index == 1,
            Pseudo::LastChild => {
                let at = t.position(n);
                at.index == at.count
            }
            Pseudo::OnlyChild => t.position(n).count == 1,
            Pseudo::FirstOfType => t.position(n).type_index == 1,
            Pseudo::LastOfType => {
                let at = t.position(n);
                at.type_index == at.type_count
            }
            Pseudo::OnlyOfType => t.position(n).type_count == 1,
            Pseudo::NthOfType(nth) => holds(nth, t.position(n).type_index),
            Pseudo::NthLastOfType(nth) => {
                let at = t.position(n);
                holds(nth, at.type_count + 1 - at.type_index)
            }
            Pseudo::Dir(ltr) => t.is_rtl(n) != *ltr,
        }
    }

    /// Whether node `n` has the attribute and its value fits. `class` is the node's classes: a node
    /// without one has no `class` attribute, and its value is the classes joined by single spaces.
    fn attribute(&mut self, a: &AttrSelector, n: T::Key) -> bool {
        let t = self.tree;
        if a.name == "class" {
            let classes = t.classes(n);
            if classes.is_empty() {
                return false;
            }
            return match a.op {
                AttrOp::Exists => true,
                AttrOp::Includes if a.case != AttrCase::Insensitive => {
                    !a.value.is_empty() && classes.iter().any(|c| *c == a.value)
                }
                _ => a.holds(&classes.join(" ")),
            };
        }
        t.attribute(n, &a.name).is_some_and(|v| a.holds(v))
    }

    /// Whether a relative selector of `:has()` matches from `anchor`: some node it can reach
    /// is its subject, and its leftmost compound is joined to the anchor by its combinator.
    fn has(&mut self, r: &Relative, anchor: T::Key, depth: u32) -> bool {
        let t = self.tree;
        let mut scope: Vec<T::Key> = Vec::new();
        let push_subtree = |root: T::Key, scope: &mut Vec<T::Key>| {
            let mut stack = vec![root];
            while let Some(x) = stack.pop() {
                scope.push(x);
                stack.extend(t.children(x).iter().rev().copied());
            }
        };
        match r.combinator {
            Combinator::Descendant | Combinator::Child => {
                for c in t.children(anchor) {
                    push_subtree(*c, &mut scope);
                }
            }
            Combinator::Next | Combinator::Later => {
                for k in t.place(anchor).after {
                    push_subtree(*k, &mut scope);
                }
            }
        }
        scope
            .into_iter()
            .any(|x| self.relative(&r.selector, 0, x, r.combinator, anchor, depth))
    }

    /// [`chain`](Self::chain) for a relative selector: past its leftmost compound, the anchor.
    fn relative(
        &mut self,
        sel: &Selector,
        k: usize,
        n: T::Key,
        to_anchor: Combinator,
        anchor: T::Key,
        depth: u32,
    ) -> bool {
        let c = if k == 0 {
            &sel.subject
        } else {
            &sel.rest[k - 1].1
        };
        if !self.compound(c, n, false, depth) {
            return false;
        }
        let t = self.tree;
        let (comb, last) = match sel.rest.get(k) {
            Some((comb, _)) => (*comb, false),
            None => (to_anchor, true),
        };
        let step = |m: &mut Self, x: T::Key| {
            if last {
                x == anchor
            } else {
                m.relative(sel, k + 1, x, to_anchor, anchor, depth)
            }
        };
        match comb {
            Combinator::Child => t.parent(n).is_some_and(|p| step(self, p)),
            Combinator::Descendant => {
                let mut a = t.parent(n);
                while let Some(p) = a {
                    if step(self, p) {
                        return true;
                    }
                    if p == anchor {
                        return false;
                    }
                    a = t.parent(p);
                }
                false
            }
            Combinator::Next => t
                .place(n)
                .before
                .iter()
                .rev()
                .find(|k| !t.is_text(**k))
                .is_some_and(|p| step(self, *p)),
            Combinator::Later => t.place(n).before.iter().rev().any(|p| step(self, *p)),
        }
    }
}
