//! What a change on one node can restyle elsewhere: invalidation sets, as browsers keep them.
//!
//! For every compound of a rule that is not its subject's own top level, each feature it reads — a state bit, a
//! class, an attribute — gives an entry: which node X can be that compound (its own classes, element and
//! attributes, [`Req`]), how far from X the rule's subject is ([`Reach`]), and what the subject must have
//! ([`Req`] again). A change of the feature on X then restyles only the nodes in reach that can be the subject:
//! a press on a `.card` does nothing for `.group:active .meter`, and a press on a `.group` restyles its
//! `.meter`s, not its whole subtree or its siblings'.
//!
//! What this doesn't cover is left to the caller's other marking: the changed node itself (always restyled),
//! `:has()` (its anchors are marked and matched again; [`crate::ComplexIndex::readers`]), and positions. A
//! feature read where the reach can't be told exactly (inside `:nth-child(… of S)`) gets [`Reach::Wide`]: the
//! node's subtree and every sibling's, as before these entries.

use crate::hash::FxHashMap;

use css_schema::{Combinator, ComponentId, Compound, Pseudo, Selector, StyleSheet};

/// What a node must have to be a compound, from the compound's own top level (its lists are left out: a wider
/// answer is still a right one).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Req {
    pub component: Option<ComponentId>,
    pub classes: Vec<String>,
    /// Own attribute names (`data-*`, `aria-*`, `role`).
    pub attributes: Vec<String>,
}

impl Req {
    fn of(c: &Compound) -> Req {
        Req {
            component: c.component,
            classes: c.classes.clone(),
            attributes: c
                .pseudo
                .iter()
                .filter_map(|p| match p.known() {
                    Some(Pseudo::Attr(a))
                        if a.name.starts_with("data-")
                            || a.name.starts_with("aria-")
                            || matches!(a.name.as_str(), "role" | "dir") =>
                    {
                        Some(a.name.clone())
                    }
                    _ => None,
                })
                .collect(),
        }
    }

    /// Whether it asks nothing: every node fits.
    pub fn is_any(&self) -> bool {
        self.component.is_none() && self.classes.is_empty() && self.attributes.is_empty()
    }

    /// Whether a node with this element, these classes and these own attributes can be the compound.
    pub fn fits(&self, component: ComponentId, classes: &[String], attributes: &[(Box<str>, Box<str>)]) -> bool {
        self.component.is_none_or(|k| k == component)
            && self.classes.iter().all(|c| classes.contains(c))
            && self
                .attributes
                .iter()
                .all(|a| attributes.iter().any(|(k, _)| **k == **a))
    }
}

/// Where a rule's subject is from the node X whose feature changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    /// X itself.
    Own,
    /// Below X.
    Subtree,
    /// A sibling after X (the next element only when `next`), or below one when `subtree`.
    Siblings { next: bool, subtree: bool },
    /// Anywhere in X's subtree or its siblings' subtrees.
    Wide,
}

impl Reach {
    /// The reach of `self` (from X to a node N) followed by `then` (from N to the subject).
    fn then(self, then: Reach) -> Reach {
        match (self, then) {
            (Reach::Wide, _) | (_, Reach::Wide) => Reach::Wide,
            (Reach::Own, r) => r,
            (r, Reach::Own) => r,
            // Below X, then below it or beside it: still below X (N is not X).
            (Reach::Subtree, _) => Reach::Subtree,
            (Reach::Siblings { next, .. }, Reach::Subtree) => Reach::Siblings { next, subtree: true },
            (Reach::Siblings { subtree: a, .. }, Reach::Siblings { subtree: b, .. }) => Reach::Siblings {
                next: false,
                subtree: a || b,
            },
        }
    }
}

/// One entry: where the subject is from a node that can be the reading compound, and what it must have.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub reader: Req,
    pub reach: Reach,
    pub subject: Req,
}

/// The entries of a stylesheet, by the feature whose change they answer.
#[derive(Debug, Default)]
pub struct Invalidation {
    /// Per state bit: entries whose compound names it.
    states: Vec<(u16, Entry)>,
    classes: FxHashMap<String, Vec<Entry>>,
    attributes: FxHashMap<String, Vec<Entry>>,
}

impl Invalidation {
    pub(crate) fn new(sheet: &StyleSheet) -> Self {
        let mut ix = Invalidation::default();
        for r in &sheet.rules {
            let subject = Req::of(&r.selector.subject);
            ix.selector(&r.selector, Reach::Own, &subject, true, 0);
        }
        for list in ix.classes.values_mut().chain(ix.attributes.values_mut()) {
            dedup(list);
        }
        let mut states = std::mem::take(&mut ix.states);
        states.dedup();
        ix.states = states;
        ix
    }

    /// The entries for a change of any of the state bits `changed`.
    pub fn states(&self, changed: u16) -> impl Iterator<Item = &Entry> {
        self.states
            .iter()
            .filter(move |(bits, _)| bits & changed != 0)
            .map(|(_, e)| e)
    }

    /// The entries for a change of the class.
    pub fn class(&self, class: &str) -> &[Entry] {
        self.classes.get(class).map_or(&[], Vec::as_slice)
    }

    /// The entries for a change of the attribute (ASCII lowercase).
    pub fn attribute(&self, name: &str) -> &[Entry] {
        self.attributes.get(name).map_or(&[], Vec::as_slice)
    }

    /// Collects the entries of `sel`, whose subject node is reached from the outer rule's subject as `outer`
    /// says (`Own` for a rule's selector; the compound's reach for a list inside it). `top`: `sel` is a rule's
    /// selector, whose subject's own features are its node's own (not collected).
    fn selector(&mut self, sel: &Selector, outer: Reach, subject: &Req, top: bool, depth: u32) {
        if depth > Selector::MAX_NESTING {
            return;
        }
        let compounds = std::iter::once(&sel.subject).chain(sel.rest.iter().map(|(_, c)| c));
        for (j, c) in compounds.enumerate() {
            // From compound j's node to `sel`'s subject: the combinator just right of it says where; anything
            // further right below a sibling makes it a sibling's subtree.
            let local = if j == 0 {
                Reach::Own
            } else {
                let right = &sel.rest[..j];
                let down = |k: &Combinator| matches!(k, Combinator::Descendant | Combinator::Child);
                match right[j - 1].0 {
                    Combinator::Descendant | Combinator::Child => Reach::Subtree,
                    first => {
                        // The run of sibling combinators right of the compound: one `+` alone is the next
                        // element (then its subtree when a descendant combinator follows).
                        let run = right[..j].iter().rev().take_while(|(k, _)| !down(k)).count();
                        Reach::Siblings {
                            next: run == 1 && first == Combinator::Next,
                            subtree: right[..j - 1].iter().any(|(k, _)| down(k)),
                        }
                    }
                }
            };
            let reach = local.then(outer);
            if !(top && j == 0) && reach != Reach::Own {
                self.compound(c, reach, subject);
            }
            for p in c.pseudo.iter().filter_map(|p| p.known()) {
                match p {
                    Pseudo::Not(l) | Pseudo::Is(l) | Pseudo::Where(l) => {
                        for s in l {
                            self.selector(s, reach, subject, false, depth + 1);
                        }
                    }
                    // `of S` is matched against the node and its siblings: wide.
                    Pseudo::NthChild(n) | Pseudo::NthLastChild(n) | Pseudo::NthOfType(n) | Pseudo::NthLastOfType(n) => {
                        for s in n.of.iter().flatten() {
                            self.selector(s, Reach::Wide, subject, false, depth + 1);
                        }
                    }
                    // `:has()` is its anchors' business (the caller marks them, their reader bits do the rest).
                    _ => {}
                }
            }
        }
    }

    /// The entries of one compound read from `reach`.
    fn compound(&mut self, c: &Compound, reach: Reach, subject: &Req) {
        let reader = Req::of(c);
        let entry = |reader: Req| Entry {
            reader,
            reach,
            subject: subject.clone(),
        };
        if c.states != 0 {
            // The classes its `:is()` / `:where()` lists put on the same node too (Tailwind's `group-active:`
            // reads `:where(.group):active`): one entry per choice of alternatives.
            for extra in crate::sheet::classes_needed_by_lists(c, 0) {
                let mut r = reader.clone();
                r.classes.extend(extra.into_iter().filter(|x| !c.classes.contains(x)));
                self.states.push((c.states, entry(r)));
            }
        }
        // A class or an attribute that comes or goes: the node may have lost the compound's other features in
        // the same change, so its requirement is not asked.
        for class in &c.classes {
            self.classes.entry(class.clone()).or_default().push(entry(Req::default()));
        }
        for p in c.pseudo.iter().filter_map(|p| p.known()) {
            match p {
                Pseudo::Attr(a) => {
                    let mut r = reader.clone();
                    r.attributes.retain(|x| *x != a.name);
                    self.attributes.entry(a.name.clone()).or_default().push(entry(r));
                }
                Pseudo::Dir(_) => {
                    let mut r = reader.clone();
                    r.attributes.retain(|x| x != "dir");
                    self.attributes.entry("dir".to_owned()).or_default().push(entry(r));
                }
                _ => {}
            }
        }
    }
}

fn dedup(list: &mut Vec<Entry>) {
    let mut out: Vec<Entry> = Vec::with_capacity(list.len());
    for e in list.drain(..) {
        if !out.contains(&e) {
            out.push(e);
        }
    }
    *list = out;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn class(c: &str) -> Compound {
        Compound {
            classes: vec![c.into()],
            ..Compound::default()
        }
    }

    fn rule(subject: Compound, rest: Vec<(Combinator, Compound)>) -> css_schema::StyleRule {
        css_schema::StyleRule {
            selector: Selector { subject, rest },
            media: None,
            container: None,
            layer: None,
            starting: false,
            exit: false,
            important: false,
            decls: Vec::new(),
            custom: Vec::new(),
        }
    }

    #[test]
    fn reaches() {
        let active = |c: &str| Compound {
            states: css_schema::State::PRESSED,
            ..class(c)
        };
        let sheet = StyleSheet {
            rules: vec![
                rule(class("x"), vec![(Combinator::Descendant, active("group"))]),
                rule(class("b"), vec![(Combinator::Next, active("a"))]),
                rule(
                    class("t"),
                    vec![(Combinator::Child, class("c")), (Combinator::Later, active("a"))],
                ),
            ],
            ..StyleSheet::default()
        };
        let ix = Invalidation::new(&sheet);
        let e: Vec<&Entry> = ix.states(css_schema::State::PRESSED).collect();
        assert_eq!(e.len(), 3);
        assert_eq!((e[0].reader.classes.as_slice(), e[0].reach), (&["group".to_owned()][..], Reach::Subtree));
        assert_eq!(e[0].subject.classes, ["x"]);
        assert_eq!(e[1].reach, Reach::Siblings { next: true, subtree: false });
        assert_eq!(e[2].reach, Reach::Siblings { next: false, subtree: true });
        // Classes: no reader requirement.
        assert_eq!(ix.class("group")[0].reach, Reach::Subtree);
        assert!(ix.class("x").is_empty(), "a subject's own class is its node's");
    }

    #[test]
    fn composes_through_lists() {
        // Tailwind's `group-active:`: `.u:is(:where(.group):active *)`.
        let inner = Selector {
            subject: Compound::default(),
            rest: vec![(
                Combinator::Descendant,
                Compound {
                    states: css_schema::State::PRESSED,
                    pseudo: vec![css_schema::Ext::Known(Pseudo::Where(vec![Selector::compound(class("group"))]))],
                    ..Compound::default()
                },
            )],
        };
        let subject = Compound {
            pseudo: vec![css_schema::Ext::Known(Pseudo::Is(vec![inner]))],
            ..class("u")
        };
        let ix = Invalidation::new(&StyleSheet {
            rules: vec![rule(subject, Vec::new())],
            ..StyleSheet::default()
        });
        let e: Vec<&Entry> = ix.states(css_schema::State::PRESSED).collect();
        assert_eq!(e.len(), 1);
        assert_eq!(e[0].reach, Reach::Subtree);
        assert_eq!(e[0].subject.classes, ["u"]);
        assert_eq!(ix.class("group")[0].reach, Reach::Subtree);
        assert!(Reach::Siblings { next: true, subtree: false }.then(Reach::Subtree) == Reach::Siblings { next: true, subtree: true });
    }
}
